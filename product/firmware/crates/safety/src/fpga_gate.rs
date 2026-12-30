// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Gate on the FPGA bus (GPIOE PE0-PE10, [HIS] HIS 80), like the TX lock.
//!
//! HIS 80 (`6e2208a`): strobe polarity and timing and the bus turnaround (who drives D0-D7 when)
//! are not measured, bus contention is a hardware risk, and the meaning and safe values of the
//! 0x01 config frame bytes 0 and 9-18 (per-rate calibration among them) are unknown. Coordinator,
//! 2026-11-21: the image must not drive PE0-PE7 or any FPGA bus strobe unless the bus parameters
//! are set from a cleared HIS; until then the pins stay undriven and DDC0 reports reason 2.
//!
//! HIS 80 at `5292ba8` (gate review 8) answers part of it: STB and CMD are active-high pulses;
//! the MCU drives D0-D7 for commands and writes, switches them to inputs for reads, the FPGA
//! drives while STB is high, and the MCU may drive again only after STB is low; samples are
//! big-endian 24-bit, one strobe per byte, six per sample; DRDY most likely rising; f_clk
//! 122.88 MHz as the word scale (all MEDIUM). Still not known: set-up, strobe width and turnaround
//! times, I/Q order, which tuning word is DDC0, and the meaning and safe values of 0x01 byte 0 and
//! bytes 9-18. The spec names the frame P-RX-2 (0042); 0060 takes its values from the unit's
//! calibration set (rx_frame.rs), so the gate holds only the bus timing. So the parameter set stays incomplete and
//! the gate stays closed. Safety rule of HIS 80: any 0x01 write while byte 0 is not understood
//! only with the RF section in the HIS 85 safe state (byte 0 may hold a TX enable).
//!
//! The gate is in the types: every bus access takes a [`BusPermit`], and the only way to get
//! one is [`permit`], which needs a complete [`BusParams`] set from [`CLEARED`] (the radio) or,
//! with the build feature `emulator-fpga-bus`, from [`EMULATOR`] (emulator runs only; values
//! that came through the HIS as emulator observations). Both are compile-time constants:
//! nothing received over the network can open the gate. Both are `None` today.

/// Bus parameters, each from the HIS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusParams {
    /// Level of the STB (PE9) strobe while active.
    pub strobe_active_high: bool,
    /// Level of CMD (PE8) while a command byte is latched.
    pub cmd_active_high: bool,
    /// Data set-up before the strobe edge, ns.
    pub setup_ns: u32,
    /// Strobe active width, ns.
    pub strobe_ns: u32,
    /// Time from releasing D0-D7 (MCU inputs) to the FPGA driving them, and back, ns.
    pub turnaround_ns: u32,
    /// The DRDY (PE10) edge that marks new samples: rising (HIS 80) if true.
    pub drdy_rising: bool,
}
/// The core clock the bus waits are counted in: SYSCLK is the HSI, 64 MHz, no PLL
/// (board/common console.rs `HSI_HZ`; crates/layout/tests/forbidden.rs pins the two equal).
pub const CORE_HZ: u32 = 64_000_000;

/// A wait of `ns` in core cycles, as the board's busy-wait counts it: `ns * CORE_HZ / 1e9 + 1`,
/// the same rounding the board's wait used before the permit carried the counts, so the bus
/// timing a permit states is kept exactly.
pub const fn wait_cycles(ns: u32) -> u32 {
    ((ns as u64 * CORE_HZ as u64) / 1_000_000_000 + 1) as u32
}

/// The permit's waits in core cycles, worked out once from its parameters when the permit's
/// constant is built (at compile time), so the DRDY interrupt does no u64 divide per service
/// (fw-m4's R1 note; coordinator, 10 Dec).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusWaits {
    pub setup: u32,
    pub strobe: u32,
    pub turnaround: u32,
}

impl BusWaits {
    pub const fn of(p: &BusParams) -> BusWaits {
        BusWaits { setup: wait_cycles(p.setup_ns), strobe: wait_cycles(p.strobe_ns), turnaround: wait_cycles(p.turnaround_ns) }
    }
}

/// GPIOE MODER with D0-D7 (PE0-PE7, MODER bits 0-15) all outputs (0b01 each), every other pin's
/// bits exactly as they are: one write for the eight pins (the product's choice). [HIS] HIS 80
/// (his/next d3da8b9e, "Bus cycle", F4-Q1): inputs before the FPGA drives them, back to outputs
/// only after STB is low.
pub const fn moder_d0_d7_out(moder: u32) -> u32 {
    (moder & !0xFFFF) | 0x5555
}

/// GPIOE MODER with D0-D7 all inputs (0b00 each), every other pin's bits as they are.
pub const fn moder_d0_d7_in(moder: u32) -> u32 {
    moder & !0xFFFF
}

/// DRDY's EXTI line 10 at EXTI15_10's entry, in the handler bound first (rx.rs DrdyHandler):
/// with `pending` (the CPU pending bit of line 10) and the reader on, serve the DRDY; clear the
/// pending bit whenever it is set. Nothing on this vector masks line 10: its IMR1 bit is written
/// only by rx::start and rx::stop (fpga.rs drdy_irq), and the CH394 INT# handler bound after it
/// touches line 13's bits only ([`ch394_int_pending`]; keyed 48's M1, openg7250's go). An edge
/// while EXTI10 is masked in EXTI_CPUIMR1 sets no pending bit, so unmasking the line later gives
/// no interrupt for it ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144, §20.6.18; VERIFIED);
/// with no mask there is no such window. An edge during a service sets the pending bit again;
/// the handler serves it in the same entry, up to [`DRDY_SERVES_PER_ENTRY`], and one left after
/// that keeps the vector pending for the next entry. An edge while the bit is still set merges
/// with it (one bit per line, not a count; [HIS] HIS 80, RM0468 §20.6.20).
///
/// The permit (rx.rs takes it in the handler) is the build's constant on a radio build, and on
/// the emulator build exists only while the emulator's identity reads true, which does not change
/// during a run; the reader is only started with a permit. If it were absent with the reader on,
/// the handler clears line 10's pending bit without the bus and serves nothing (fw-m2's N1).
/// Returns (serve, clear).
pub const fn drdy_first(pending: bool, reader_on: bool) -> (bool, bool) {
    (pending && reader_on, pending)
}

/// The most DRDY services one EXTI15_10 entry makes (M1): the edge that caused the entry and one
/// that came during its service. A further one stays pending, and the vector is entered again.
pub const DRDY_SERVES_PER_ENTRY: u32 = 2;

/// DL1 (spec ba97dbad, A3.10: a fixed budget of DRDY work per millisecond; shed edges are
/// unintended losses of B11.7): the DRDY service's time in one 1 ms slice, us, at most, counted
/// as 0149 (a1) counts it and as on 987f7d80: from DrdyHandler's admit to the end of its serves,
/// a new slice from 0. Past it the slice's further edges are shed (their pending bit cleared
/// without a serve). 192 kS/s needs more (0149: 546 us a ms at 48 kHz), so it sheds its share
/// here (T-B6-09: at most 18 %); 48 and 96 kS/s fit. The whole vector has its own cap,
/// [`DRDY_VECTOR_CAP_US`], which only a storm reaches.
pub const DRDY_BUDGET_US: u32 = 500;
/// DL1's cap on the whole vector, us a slice: every EXTI15_10 entry's time, ExtiEnter's TIM6 time
/// to ExtiLeave's, shed entries and line 13's included, carried over slices ([`drdy_carry`]).
/// Above the vector's time when the service keeps to [`DRDY_BUDGET_US`] at 192 kS/s, at the 10 %
/// DRDY tolerance too (the dl1 tests, with emu-ddc0's counts on e7793681), so only a storm
/// reaches it (emu's T-B6-09 on 987f7d80: every sample for 2 ms inside EXTI15_10 at 48 kHz, the
/// service count never shed). Thread mode and the safety executor then keep about a quarter of
/// every few ms, whatever one entry costs (emu's T-B6-09 on 987f7d80: entries about 900 us).
/// (emu's T-B10-56 and -57 on e7793681: with the whole vector against the 500 us, 25.2 % lost
/// at 192 kS/s against 13.6 % on 987f7d80.)
pub const DRDY_VECTOR_CAP_US: u32 = 750;
/// The slice: one step of A3.6's backstop counter (1 ms; board backstop.rs), its µs from TIM6's
/// counter (0 to 999): neither on embassy's clock, which a DRDY storm holds off.
pub const DRDY_SLICE_US: u32 = 1_000;

/// The vector's time kept, `busy_us` at the slice `slice_kept`, carried to the slice `slice_now`:
/// less the cap for each slice gone, never below 0 (a leaky bucket of [`DRDY_VECTOR_CAP_US`] a
/// slice). An entry dearer than the cap is not forgotten at the next slice (emu's T-B6-09 on
/// 987f7d80: one entry about 900 us, back to back, each the first of its slice and admitted at
/// 0): the edges after it are shed until its debt is paid, so over any few slices the vector
/// keeps to about the cap's share, whatever one entry costs. A counter that went back counts as
/// many slices gone. In the slice kept, the vector's time as it is, with no multiply: the same
/// value (0 slices gone take 0), in the few instructions most entries take (48 of 48 a ms at
/// 192 kS/s; emu's probe on 040ac513: the vector about 88 instructions an entry dearer than
/// 987f7d80's, 59 % of the core, and the ring short of thread time).
pub const fn drdy_carry(slice_now: u32, slice_kept: u32, busy_us: u32) -> u32 {
    let gone = slice_now.wrapping_sub(slice_kept);
    if gone == 0 {
        return busy_us;
    }
    busy_us.saturating_sub(gone.saturating_mul(DRDY_VECTOR_CAP_US))
}

/// The service's time kept, `svc_us` at the slice `slice_kept`, in the slice `slice_now`: 0 in a
/// new slice (as on 987f7d80; not carried).
pub const fn drdy_svc(slice_now: u32, slice_kept: u32, svc_us: u32) -> u32 {
    if slice_now != slice_kept { 0 } else { svc_us }
}

/// At an EXTI15_10 entry with line 10 pending: the slice now (the backstop's counter), the slice,
/// the service's time and the vector's the handlers last kept. Returns (serve, the slice and the
/// two times to keep): the service's in this slice ([`drdy_svc`]), the vector's carried to it
/// ([`drdy_carry`]); the edge is served while the service is under [`DRDY_BUDGET_US`] and the
/// vector under [`DRDY_VECTOR_CAP_US`], else shed.
pub const fn drdy_admit(slice_now: u32, slice_kept: u32, svc_us: u32, busy_us: u32) -> (bool, u32, u32, u32) {
    let svc = drdy_svc(slice_now, slice_kept, svc_us);
    let busy = drdy_carry(slice_now, slice_kept, busy_us);
    (svc < DRDY_BUDGET_US && busy < DRDY_VECTOR_CAP_US, slice_now, svc, busy)
}

/// Inside an entry, before its second serve (board rx.rs; [`DRDY_SERVES_PER_ENTRY`]): the vector's
/// time the entry was admitted with, `busy_us`, and its own time so far, `entry_us` (ExtiEnter's
/// TIM6 time to now). The second block is read only while both together stay under the cap, so
/// one entry is at most one block past it (emu's T-B6-09 on 987f7d80: an entry about 900 us).
pub const fn drdy_serve_again(busy_us: u32, entry_us: u32) -> bool {
    busy_us.saturating_add(entry_us) < DRDY_VECTOR_CAP_US
}

/// The time from TIM6's counter at `t0` to `t1` (each 0 to 999, counting up and wrapping each
/// ms), us: an entry is far shorter than a slice. One compare and a subtraction, not a division
/// (the vector's cost, as at [`drdy_carry`]): for counter values 0 to 999 the same as
/// `(t1 + 1000 - t0) % 1000` (host-tested over every pair).
pub const fn drdy_spent_us(t0: u32, t1: u32) -> u32 {
    if t1 >= t0 { t1 - t0 } else { t1 + DRDY_SLICE_US - t0 }
}

/// An entry's time from the DWT cycle counter, us: `cycles` read wrapping (the board's
/// ExtiEnter to ExtiLeave, or to a second block's test), at `per_us` core cycles a microsecond
/// (the clock tree's: board console::CORE_HZ, SYSCLK the HSI undivided), rounded to the nearest
/// us. A span of 0 cycles cannot be an entry (its handlers take hundreds): the counter is off,
/// stopped or reset (TRCENA cleared, a debugger, a DWT reset), so it is taken as the bucket full
/// (u32::MAX), never as no time: every edge after it is shed, counted lost (spec 9686ae02, A3.10:
/// DDC0 stops until a reset with its losses in rx_lost; the board keeps the bucket full while the
/// stop is latched and raises INTERNAL_ERROR dl1-cycle-counter). Fail-safe; otherwise the same
/// unit as TIM6's us (gate on the DWT step).
pub const fn drdy_cycles_us(cycles: u32, per_us: u32) -> u32 {
    if cycles == 0 { u32::MAX } else { cycles.saturating_add(per_us / 2) / per_us }
}

/// At EXTI15_10's leave (board rx.rs dl1_leave, from ExtiLeave): the entry's whole time `spent_us`
/// (ExtiEnter's TIM6 time to ExtiLeave's) added to the vector's, for every entry, served, shed or
/// line 13's alone, so the cap bounds the vector, not only its services (emu's T-B6-09 on
/// 987f7d80). The vector's time is carried to the slice the entry ends in ([`drdy_carry`]) and
/// the entry counts there whole; the service's is 0 there if that is a new slice ([`drdy_svc`]).
/// Returns the slice and the two times to keep.
pub const fn drdy_leave(slice_now: u32, slice_kept: u32, svc_us: u32, busy_us: u32, spent_us: u32) -> (u32, u32, u32) {
    let svc = drdy_svc(slice_now, slice_kept, svc_us);
    let busy = drdy_carry(slice_now, slice_kept, busy_us);
    (slice_now, svc, busy.saturating_add(spent_us))
}

/// The CH394 INT#'s EXTI line: PC13, line 13 (net.rs Ch394Int).
pub const CH394_INT_LINE: u32 = 13;

/// Whether EXTI15_10's entry wakes the net task's INT# wait (net.rs Ch394IntHandler, bound after
/// DrdyHandler in place of embassy's EXTI handler; M1): line 13 pending in `pr`, EXTI PR1 read
/// once. The handler then clears [`ch394_int_clear_word`] only; it never masks a line.
pub const fn ch394_int_pending(pr: u32) -> bool {
    pr & ch394_int_clear_word() != 0
}

/// The INT# handler's PR1 write (write 1 to clear): line 13's bit alone, never line 10's.
pub const fn ch394_int_clear_word() -> u32 {
    1 << CH394_INT_LINE
}

/// GPIOE BSRR for D0-D7 (PE0-PE7) at `byte`: each pin's set bit (0-7) where its bit is 1, its
/// reset bit (16-23) where it is 0, no other pin touched. One write, without a loop over the
/// pins (fw-m4's cost trim of the DRDY handler: the bit loop was ~80 instructions a bus byte).
pub const fn bsrr_d0_d7(byte: u8) -> u32 {
    byte as u32 | ((!byte) as u32) << 16
}

// The 0x01 frame values (byte 0, bytes 9-18, the DDC0 tuning word, the I/Q order and the
// spectral inversion) are per unit: they are P-RX-2 in the unit's calibration set, not in this
// image (0060; rx_frame.rs).

/// Parameters for the radio, from a cleared HIS. Set only by a commit that cites the HIS.
pub const CLEARED: Option<BusParams> = None;

/// Parameters for emulator runs only (the emulator DDC0 build, feature `emulator-fpga-bus`; 0134
/// (a)), from the cleared HIS 80 and the emulator model's behaviour as cleared by gate review 36
/// (Annex P "Emulator DDC0 build"; 0134 H1): STB and CMD active-high (HIS 80, MEDIUM; the model
/// takes them so), a byte latched on STB rising with CMD high for a command (the model's choice),
/// DRDY rising (HIS 80; the model pulses rising edges). The model checks no timing (0134 H1), so
/// set-up, strobe width and turnaround are 0. These are the model's values, never the radio's
/// (F4-Q1 stays open): no other build holds this constant.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const EMULATOR: Option<BusParams> = Some(BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true });

/// B2.3 "during flash work" (0065; [HIS] HIS 80 F4-Q1, MEDIUM: STB and CMD active-high): once the
/// gate is open, STB and CMD are driven low across every erase and program. The board's hold
/// (fpga.rs `hold_for_flash`) drives them to their inactive level, so that level must be low:
/// both strobes active-high. Asserted below for every parameter set a permit can carry, so a
/// set of the other polarity stops the build: the hold would then strobe, and F4-Q1 changed.
pub const fn flash_hold_level_low(p: &BusParams) -> bool {
    p.strobe_active_high && p.cmd_active_high
}

const _: () = assert!(match CLEARED {
    Some(p) => flash_hold_level_low(&p),
    None => true,
});
#[cfg(any(test, feature = "emulator-fpga-bus"))]
const _: () = assert!(match EMULATOR {
    Some(p) => flash_hold_level_low(&p),
    None => true,
});

/// Permission to drive the FPGA bus. Made only by [`permit`].
// The private field seals the struct against every other module of this crate too, which
// `#[non_exhaustive]` would not (it only seals it against other crates).
#[allow(clippy::manual_non_exhaustive)]
#[derive(Debug)]
pub struct BusPermit {
    pub params: BusParams,
    /// `params`' waits in core cycles ([`BusWaits::of`]), built with the permit's constant.
    pub waits: BusWaits,
    _sealed: (),
}

/// The radio's permit's parameters with their waits, worked out at compile time (every build but
/// the emulator DDC0 build, and the host tests).
#[cfg(any(test, not(feature = "emulator-fpga-bus")))]
const CLEARED_PERMIT: Option<(BusParams, BusWaits)> = match CLEARED {
    Some(p) => Some((p, BusWaits::of(&p))),
    None => None,
};

/// The emulator DDC0 build's, likewise.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
const EMULATOR_PERMIT: Option<(BusParams, BusWaits)> = match EMULATOR {
    Some(p) => Some((p, BusWaits::of(&p))),
    None => None,
};

/// This build's one permit source: [`EMULATOR`] in the emulator DDC0 build, else [`CLEARED`],
/// as [`permit`] takes them.
#[cfg(feature = "emulator-fpga-bus")]
const BUILD_PERMIT: Option<(BusParams, BusWaits)> = EMULATOR_PERMIT;
#[cfg(not(feature = "emulator-fpga-bus"))]
const BUILD_PERMIT: Option<(BusParams, BusWaits)> = CLEARED_PERMIT;

/// The waits of this build's permit as constants, for the board's waits counted at build time
/// (P2-1; gate's view: the constants are the cleared permit's values only). Every permit
/// [`permit`] makes in this build carries exactly these waits (tests below). Without a permit
/// source no bus code runs; the constant is then the longest wait, never a short one.
pub const BUILD_WAITS: BusWaits = match BUILD_PERMIT {
    Some((_, w)) => w,
    None => BusWaits { setup: u32::MAX, strobe: u32::MAX, turnaround: u32::MAX },
};

impl BusPermit {
    /// A permit for host tests of code that needs one (the frame layout); never in a build.
    #[cfg(test)]
    pub(crate) fn for_test() -> BusPermit {
        let params = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true };
        BusPermit { params, waits: BusWaits::of(&params), _sealed: () }
    }
}

/// The bus permit of this build, if any. Every FPGA bus access takes one, the DRDY interrupt's
/// included, so this is the bus path itself.
///
/// The emulator DDC0 build (feature `emulator-fpga-bus`, set only by the app's `emu-ddc0`; 0134
/// (a) items 2 and 3): [`EMULATOR`], and only while the emulator's identity is present, read here
/// at every call, as 0129 reads it in the key path. The Main reads 0 there ([HIS] HIS 10), so the
/// gate stays closed on a radio however the image got there (an SWD flash goes past the boot and
/// update checks). Absent, the gate stays closed and [`closed_for_identity_first`] tells the
/// build to log why.
pub fn permit() -> Option<BusPermit> {
    #[cfg(feature = "emulator-fpga-bus")]
    {
        emulator_permit(EMULATOR_PERMIT, identity_word, &CLOSED)
    }
    #[cfg(not(feature = "emulator-fpga-bus"))]
    {
        CLEARED_PERMIT.map(|(params, waits)| BusPermit { params, waits, _sealed: () })
    }
}

/// The emulator DDC0 build's permit, given its parameters and the identity read (0134 (a) item
/// 3). The identity is read only when there are parameters to open the gate with.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
fn emulator_permit(permit: Option<(BusParams, BusWaits)>, read_identity: impl FnOnce() -> u32, closed: &ClosedReport) -> Option<BusPermit> {
    let (params, waits) = permit?;
    if emulator_open(read_identity, closed) { Some(BusPermit { params, waits, _sealed: () }) } else { None }
}

/// The emulator DDC0 build's identity check, read at every call (never kept across calls): open
/// only while the emulator's identity reads true; else the closed report set. [`permit`] and
/// [`with_permit`] both take it.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
fn emulator_open(read_identity: impl FnOnce() -> u32, closed: &ClosedReport) -> bool {
    if crate::emu_keys::may_key(read_identity()) {
        true
    } else {
        closed.closed.store(true, core::sync::atomic::Ordering::Relaxed);
        false
    }
}

/// This build's permit as a value, for [`with_permit`]: [`BUILD_PERMIT`] made a permit once, at
/// build time. Private: the only way to it is [`with_permit`], which in the emulator DDC0 build
/// lends it only after [`emulator_open`] at that call.
static BUILD_PERMIT_VALUE: Option<BusPermit> = match BUILD_PERMIT {
    Some((params, waits)) => Some(BusPermit { params, waits, _sealed: () }),
    None => None,
};

/// [`permit`] lent to `f` for this call only, for the DRDY interrupt (board rx.rs
/// DrdyHandler): the same answer, without copying the permit onto the stack at every entry
/// (about 20 instructions an entry, at 48 entries a ms at 192 kS/s; emu's T-B10-56 bisect: the
/// loss follows the vector's instructions). The borrow is the call's alone (`f` takes any
/// lifetime, so the permit cannot be kept past it: a compile error), the permit stays sealed (no
/// Clone or Copy) and [`BUILD_PERMIT_VALUE`] private. In the emulator DDC0 build the identity is
/// read here, inside the call, at every call (a volatile read, [`identity_word`]), as in
/// [`permit`]; in every other build it is [`CLEARED_PERMIT`]'s, `None`, so no bus code runs on a
/// radio. Returns `f`'s result, or `None` with the gate closed.
#[inline(always)]
pub fn with_permit<R>(f: impl FnOnce(&BusPermit) -> R) -> Option<R> {
    let p = BUILD_PERMIT_VALUE.as_ref()?;
    #[cfg(feature = "emulator-fpga-bus")]
    {
        if !emulator_open(identity_word, &CLOSED) {
            return None;
        }
    }
    Some(f(p))
}

/// The word at the emulator's identity address ([`crate::emu_keys::IDENTITY_ADDR`]; [HIS] HIS 10:
/// undefined space that reads 0 on the Main, with no bus error).
#[cfg(all(feature = "emulator-fpga-bus", target_os = "none"))]
fn identity_word() -> u32 {
    // SAFETY: a 32-bit read of undefined space inside the PWR block, which reads 0 on the Main
    // and faults nothing ([HIS] HIS 10); the emulator answers its identity there (0129).
    unsafe { core::ptr::read_volatile(crate::emu_keys::IDENTITY_ADDR as *const u32) }
}

/// A host build of the feature (its tests): never the emulator, unless a test of this module sets
/// the word (`tests::HOST_IDENTITY`, per test thread), so that a test reaches `permit`'s open path.
#[cfg(all(feature = "emulator-fpga-bus", not(target_os = "none")))]
fn identity_word() -> u32 {
    #[cfg(test)]
    {
        tests::HOST_IDENTITY.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        0
    }
}

/// Whether the gate stayed closed for a missing identity, and whether that was reported.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
struct ClosedReport {
    closed: core::sync::atomic::AtomicBool,
    reported: core::sync::atomic::AtomicBool,
}

#[cfg(any(test, feature = "emulator-fpga-bus"))]
impl ClosedReport {
    const fn new() -> Self {
        ClosedReport { closed: core::sync::atomic::AtomicBool::new(false), reported: core::sync::atomic::AtomicBool::new(false) }
    }

    fn first(&self) -> bool {
        use core::sync::atomic::Ordering::Relaxed;
        self.closed.load(Relaxed) && !self.reported.swap(true, Relaxed)
    }
}

#[cfg(any(test, feature = "emulator-fpga-bus"))]
static CLOSED: ClosedReport = ClosedReport::new();

/// True once, the first time it is asked after the gate stayed closed for a missing identity: the
/// emulator DDC0 build then logs [`NO_IDENTITY`] (0134 (a) item 3: "the build logs why"), once per
/// start, not once per DRDY.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub fn closed_for_identity_first() -> bool {
    CLOSED.first()
}

/// The log line of a gate kept closed for a missing identity, logged as "TEST " followed by this
/// text (board/check-no-test-text.py: never in a release image).
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const NO_IDENTITY: &str = "emu-ddc0: no emulator identity: FPGA bus gate closed";

/// The BSRR word that sets pin `n` (0-15) of a port high, or low (RM0468 GPIO BSRR: BSn at bit n,
/// BRn at bit n + 16).
pub const fn bsrr_pin(n: usize, high: bool) -> u32 {
    if high { 1 << n } else { 1 << (n + 16) }
}

/// The strobes of one I/Q sample in an RX I&Q read: six, one a byte ([HIS] HIS 80, F4-Q4).
pub const SAMPLE_STROBES: usize = 6;

/// One byte's bus cycle of a read, as the board does it (board/app fpga.rs): STB to its active
/// level and the strobe wait (with its read-back and DSB), the data latched from D0-D7, STB back
/// and the set-up wait. [`read_bytes`] runs it; the host tests record it.
pub trait ReadCycle {
    fn strobe_on(&self);
    fn latch(&self) -> u8;
    fn strobe_off(&self);
}

/// Read `out.len()` bytes, one bus cycle each, in order (P2-2): whole samples as six cycles
/// unrolled (no loop test between a sample's bytes), then any bytes left one at a time (a ring
/// wrap can split a sample: rx.rs Ring::push_with). The same cycles in the same order as a loop
/// over the bytes, for every length (tested 0 to 48).
#[inline(always)]
pub fn read_bytes<B: ReadCycle>(bus: &B, out: &mut [u8]) {
    let (samples, rest) = out.as_chunks_mut::<SAMPLE_STROBES>();
    for s in samples {
        // Written out: the six cycles of a sample with no loop test between them (an array
        // expression's elements are evaluated left to right).
        *s = [read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus)];
    }
    for b in rest {
        *b = read_cycle(bus);
    }
}

#[inline(always)]
fn read_cycle<B: ReadCycle>(bus: &B) -> u8 {
    bus.strobe_on();
    let b = bus.latch();
    bus.strobe_off();
    b
}

/// Commands that MUST NOT be sent ([HIS] HIS 80; 0x0B since his/next 7ca84726, gate review 51:
/// an 8-byte read of factory firmware V2.0.1, meaning unknown).
pub const FORBIDDEN_COMMANDS: [u8; 5] = [0x05, 0x06, 0x09, 0x0A, 0x0B];

/// [`FORBIDDEN_COMMANDS`] as a bit mask over the codes 0 to 31, built at compile time (every
/// listed code is below 32, asserted here), so the check before every command is a shift and a
/// test, not a search of the list (0149 (a1), lever (iv): about 30 instructions a DRDY service).
pub const FORBIDDEN_MASK: u32 = {
    let mut m = 0u32;
    let mut i = 0;
    while i < FORBIDDEN_COMMANDS.len() {
        assert!(FORBIDDEN_COMMANDS[i] < 32);
        m |= 1 << FORBIDDEN_COMMANDS[i];
        i += 1;
    }
    m
};

/// Whether `code` is on HIS 80's "MUST NOT be sent" list: exactly [`FORBIDDEN_COMMANDS`]'s codes
/// (host-tested on all 256), by [`FORBIDDEN_MASK`].
#[inline(always)]
pub const fn forbidden_command(code: u8) -> bool {
    code < 32 && (FORBIDDEN_MASK >> code) & 1 != 0
}

/// The commands this firmware may send, with a permit ([HIS] HIS 80 command table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Loopback = 0x00,
    Config = 0x01,
    Status = 0x02,
    RxIq = 0x04,
    Version = 0x08,
}

impl Command {
    pub const fn code(self) -> u8 {
        self as u8
    }
}

#[cfg(test)]
mod dl1_tests {
    use super::*;

    /// DL1: the service's budget per 1 ms slice; a new slice starts it at 0; services in budget
    /// are served, edges past it shed; TIM6's counter wraps each ms.
    #[test]
    fn the_drdy_service_keeps_to_its_budget_per_slice_and_sheds_past_it_dl1() {
        // 48 services of about 7 us in a slice, 336 us: never shed.
        let (mut slice, mut svc) = (5u32, 0u32);
        for _ in 0..48 {
            let (serve, s, v, b) = drdy_admit(5, slice, svc, 0);
            assert!(serve && b == 0);
            slice = s;
            svc = v + 7;
        }
        assert_eq!(svc, 336);
        // Services of 20 us back to back: served until 500 us, then shed for the rest of the
        // slice; the next slice serves again, its service time from 0 (not carried).
        let (mut slice, mut svc, mut served, mut shed) = (9u32, 0u32, 0, 0);
        for _ in 0..200 {
            let (serve, s, v, _) = drdy_admit(9, slice, svc, 0);
            slice = s;
            svc = v;
            if serve {
                served += 1;
                svc += 20;
            } else {
                shed += 1;
            }
        }
        assert_eq!((served, shed), (25, 175), "500 us of service, the rest shed");
        assert_eq!(drdy_admit(10, slice, svc, 0), (true, 10, 0, 0), "the next slice serves again");
        assert_eq!(drdy_svc(10, 9, 600), 0);
        assert_eq!(drdy_svc(9, 9, 600), 600);
        // The vector's cap alone sheds too, the service under its budget.
        assert_eq!(drdy_admit(9, 9, 0, DRDY_VECTOR_CAP_US), (false, 9, 0, DRDY_VECTOR_CAP_US));
        assert_eq!(drdy_admit(9, 9, 0, DRDY_VECTOR_CAP_US - 1), (true, 9, 0, DRDY_VECTOR_CAP_US - 1));
        assert_eq!(drdy_admit(9, 9, DRDY_BUDGET_US, 0), (false, 9, DRDY_BUDGET_US, 0));
        // TIM6's counter: 0 to 999, wrapping each ms.
        assert_eq!((drdy_spent_us(100, 107), drdy_spent_us(995, 3), drdy_spent_us(0, 0)), (7, 8, 0));
    }

    /// How DL1 counts, for the model: as on 987f7d80 (the service only, from 0 each slice), as on
    /// 52fcfaa7 (the whole vector against the 500 us, from 0 each slice, no test before a second
    /// block), or as now (the service as on 987f7d80, and the whole vector carried against the
    /// cap, drdy_serve_again).
    #[derive(Clone, Copy, PartialEq)]
    enum Count {
        Service,
        WholePerSlice,
        Both,
    }

    /// The costs an entry has, cycles at 64 MHz (one instruction a cycle, the emulator's model):
    /// `serve`, a block's (the handlers' whole, from the vector's first instruction to its
    /// return); `shed`, a shed entry's; `service`, the part of a serve the service count spans.
    #[derive(Clone, Copy)]
    struct Cost {
        serve: u64,
        shed: u64,
        service: u64,
    }

    impl Cost {
        /// Each figure times `num / den` (the emulator's time against its instruction count).
        const fn scaled(self, num: u64, den: u64) -> Cost {
            Cost { serve: self.serve * num / den, shed: self.shed * num / den, service: self.service * num / den }
        }
    }

    /// What the model gives: thread mode's cycles per 1 ms slice, its longest gap, cycles, the
    /// blocks served and the entries shed, those shed by the vector's cap alone, and the vector's
    /// largest time kept at an admit, us.
    struct Run {
        thread: std::vec::Vec<u64>,
        gap_max: u64,
        served: u64,
        shed: u64,
        cap_shed: u64,
        busy_max: u32,
    }

    /// The vector at 64 MHz with DRDY edges at `drdy_hz`, entries back to back while one is
    /// pending, as the NVIC tail-chains them; up to DRDY_SERVES_PER_ENTRY blocks an entry, the
    /// second while an edge came during the first.
    fn model(count: Count, c: Cost, drdy_hz: u64, slices: u64) -> Run {
        const HZ: u64 = 64_000_000;
        const SLICE: u64 = HZ / 1_000;
        // Stacking before ExtiEnter's time, and the return after ExtiLeave's: in each entry's cost.
        const PRE: u64 = 12;
        const POST: u64 = 10;
        let end_all = slices * SLICE;
        let edge = |k: u64| k * HZ / drdy_hz;
        let us = |c: u64| ((c / 64) % 1_000) as u32;
        let ctr = |c: u64| (c / SLICE) as u32;
        let (mut slice, mut svc, mut busy) = (0u32, 0u32, 0u32);
        let mut r = Run { thread: std::vec![0u64; slices as usize], gap_max: 0, served: 0, shed: 0, cap_shed: 0, busy_max: 0 };
        let (mut t, mut k, mut pending) = (0u64, 0u64, false);
        let mut gap_from = 0u64;
        while t < end_all {
            if !pending {
                // Thread mode runs to the next edge.
                let e = edge(k).max(t);
                if e > t {
                    r.gap_max = r.gap_max.max(t - gap_from);
                    gap_from = e.min(end_all);
                }
                let mut x = t;
                while x < e.min(end_all) {
                    let stop = ((x / SLICE + 1) * SLICE).min(e);
                    r.thread[(x / SLICE) as usize] += stop - x;
                    x = stop;
                }
                t = e;
                k += 1;
                pending = true;
                continue;
            }
            t += PRE;
            let t0 = t;
            let ok = match count {
                Count::Both => {
                    let (ok, s, v, b) = drdy_admit(ctr(t), slice, svc, busy);
                    r.busy_max = r.busy_max.max(b);
                    if !ok && v < DRDY_BUDGET_US {
                        r.cap_shed += 1;
                    }
                    (slice, svc, busy) = (s, v, b);
                    ok
                }
                Count::Service => {
                    svc = drdy_svc(ctr(t), slice, svc);
                    slice = ctr(t);
                    svc < DRDY_BUDGET_US
                }
                Count::WholePerSlice => {
                    busy = if ctr(t) != slice { 0 } else { busy };
                    slice = ctr(t);
                    busy < DRDY_BUDGET_US
                }
            };
            if ok {
                let mut served = 0;
                while pending && served < DRDY_SERVES_PER_ENTRY {
                    if served != 0 && count == Count::Both && !drdy_serve_again(busy, drdy_spent_us(us(t0), us(t))) {
                        break;
                    }
                    pending = false;
                    t += c.serve;
                    served += 1;
                    r.served += 1;
                    while edge(k) <= t {
                        k += 1;
                        pending = true;
                    }
                }
                // The service's time: its span of each block, from the admit to the serves' end.
                if count != Count::WholePerSlice {
                    svc = svc.wrapping_add(drdy_spent_us(us(t0), us(t0 + c.service * served as u64)));
                }
            } else {
                pending = false;
                r.shed += 1;
                t += c.shed;
            }
            match count {
                Count::Both => (slice, svc, busy) = drdy_leave(ctr(t), slice, svc, busy, drdy_spent_us(us(t0), us(t))),
                Count::WholePerSlice => {
                    busy = if ctr(t) != slice { 0 } else { busy }.saturating_add(drdy_spent_us(us(t0), us(t)));
                    slice = ctr(t);
                }
                Count::Service => {}
            }
            t += POST;
            while edge(k) <= t {
                k += 1;
                pending = true;
            }
        }
        r.gap_max = r.gap_max.max(t.min(end_all) - gap_from);
        r
    }

    /// 040ac513's DL1 accounting as it was, for the differential test below: the carry with its
    /// multiply at every entry, the time by `% 1000`, the second-block test before the pending
    /// look.
    mod dl1_040ac513 {
        use super::super::{DRDY_BUDGET_US, DRDY_SLICE_US, DRDY_VECTOR_CAP_US};
        pub const fn carry(slice_now: u32, slice_kept: u32, busy_us: u32) -> u32 {
            let gone = slice_now.wrapping_sub(slice_kept);
            busy_us.saturating_sub(gone.saturating_mul(DRDY_VECTOR_CAP_US))
        }
        pub const fn svc(slice_now: u32, slice_kept: u32, svc_us: u32) -> u32 {
            if slice_now != slice_kept { 0 } else { svc_us }
        }
        pub const fn admit(slice_now: u32, slice_kept: u32, svc_us: u32, busy_us: u32) -> (bool, u32, u32, u32) {
            let svc = svc(slice_now, slice_kept, svc_us);
            let busy = carry(slice_now, slice_kept, busy_us);
            (svc < DRDY_BUDGET_US && busy < DRDY_VECTOR_CAP_US, slice_now, svc, busy)
        }
        pub const fn serve_again(busy_us: u32, entry_us: u32) -> bool {
            busy_us.saturating_add(entry_us) < DRDY_VECTOR_CAP_US
        }
        pub const fn spent_us(t0: u32, t1: u32) -> u32 {
            (t1 + DRDY_SLICE_US - t0) % DRDY_SLICE_US
        }
        pub const fn leave(slice_now: u32, slice_kept: u32, svc_us: u32, busy_us: u32, spent_us: u32) -> (u32, u32, u32) {
            let svc = svc(slice_now, slice_kept, svc_us);
            let busy = carry(slice_now, slice_kept, busy_us);
            (slice_now, svc, busy.saturating_add(spent_us))
        }
    }

    /// One entry of the board's DRDY handler (rx.rs DrdyHandler and dl1_leave), in 040ac513's
    /// order (`old`: the second-block test, then the pending look) or this one's (the pending
    /// look, then the test only when a second edge is there): its admit, whether a second block
    /// is read, and the times kept after its leave.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Entry {
        admit: bool,
        second: bool,
        kept: (u32, u32, u32),
    }
    #[allow(clippy::too_many_arguments)]
    fn entry(old: bool, kept: (u32, u32, u32), at: (u32, u32), second_pending: bool, svc_t: (u32, u32), mid_t: u32, leave: (u32, u32)) -> Entry {
        use dl1_040ac513 as o;
        let (slice, svc, busy) = kept;
        let (enter_slice, enter_t) = at;
        let (ok, s, v, b) = if old { o::admit(enter_slice, slice, svc, busy) } else { drdy_admit(enter_slice, slice, svc, busy) };
        let mut v = v;
        let mut second = false;
        if ok {
            // The first block (always pending: the entry came for it), then the second look.
            let entry_us = if old { o::spent_us(enter_t, mid_t) } else { drdy_spent_us(enter_t, mid_t) };
            second = if old {
                o::serve_again(b, entry_us) && second_pending
            } else {
                second_pending && drdy_serve_again(b, entry_us)
            };
            let span = if old { o::spent_us(svc_t.0, svc_t.1) } else { drdy_spent_us(svc_t.0, svc_t.1) };
            v = v.wrapping_add(span);
        }
        let spent = if old { o::spent_us(enter_t, leave.1) } else { drdy_spent_us(enter_t, leave.1) };
        let kept = if old { o::leave(leave.0, s, v, b, spent) } else { drdy_leave(leave.0, s, v, b, spent) };
        Entry { admit: ok, second, kept }
    }

    /// Gate's (1) on the cheaper vector: 040ac513's accounting and this one, side by side over
    /// generated edges and times, make the same admit and second-block decision at every entry
    /// and keep the same times after it: slice changes, gaps of several slices with no entry (the
    /// cap drained a slice gone, clamped at 0), entries crossing a slice's end, a storm at the
    /// cap (entries about as dear as a slice, back to back), and the first entry after power-on
    /// (all times 0, the counter at 0 or already past). Also every TIM6 pair: the time by compare
    /// is the time by `% 1000`; and every carry the cap's tests can meet.
    #[test]
    fn the_cheaper_dl1_accounting_decides_and_keeps_exactly_as_040ac513s_at_every_entry_t_b10_56() {
        use dl1_040ac513 as o;
        for t0 in 0..DRDY_SLICE_US {
            for t1 in 0..DRDY_SLICE_US {
                assert_eq!(drdy_spent_us(t0, t1), o::spent_us(t0, t1), "TIM6 {t0} to {t1}");
            }
        }
        for slice in [0u32, 1, 7, u32::MAX - 2, u32::MAX] {
            for gone in [0u32, 1, 2, 3, 5, 1000, u32::MAX] {
                for busy in [0u32, 1, 249, 250, 749, 750, 751, 1499, 1500, 2250, 5000, u32::MAX] {
                    let now = slice.wrapping_add(gone);
                    assert_eq!(drdy_carry(now, slice, busy), o::carry(now, slice, busy), "carry {slice} +{gone}, {busy}");
                    for svc in [0u32, 499, 500, 900] {
                        assert_eq!(drdy_admit(now, slice, svc, busy), o::admit(now, slice, svc, busy));
                        for spent in [0u32, 1, 12, 999] {
                            assert_eq!(drdy_leave(now, slice, svc, busy, spent), o::leave(now, slice, svc, busy, spent));
                        }
                    }
                }
            }
        }
        // Sequences: one entry at a time, on a clock in us; the counter its slice, TIM6 its us
        // in the slice. A small generator, the same each run.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut admits, mut seconds, mut sheds, mut crossings, mut gaps, mut over_cap) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        for run in 0..400u64 {
            // The first entry after power-on: the counter at 0, or already some slices on.
            let mut t: u64 = if run % 2 == 0 { rnd(1000) } else { rnd(50) * 1000 + rnd(1000) };
            let (mut a, mut b) = ((0u32, 0u32, 0u32), (0u32, 0u32, 0u32));
            let storm = run % 5 == 4;
            for _ in 0..3000 {
                let (slice, tim) = ((t / 1000) as u32, (t % 1000) as u32);
                // Entry cost: 192 kS/s's about 11 us, a storm's about a slice.
                let cost = if storm { 600 + rnd(500) } else { 3 + rnd(20) };
                let mid = t + 1 + rnd(cost.max(2) - 1);
                let end = t + cost;
                let svc_from = t + rnd(3);
                let svc_to = (svc_from + 1 + rnd(cost)).min(end);
                let at = (slice, tim);
                let leave = ((end / 1000) as u32, (end % 1000) as u32);
                let second_pending = rnd(3) == 0;
                let st = ((svc_from % 1000) as u32, (svc_to % 1000) as u32);
                let mt = (mid % 1000) as u32;
                let x = entry(true, a, at, second_pending, st, mt, leave);
                let y = entry(false, b, at, second_pending, st, mt, leave);
                assert_eq!(x, y, "run {run} at {t} us: {a:?} / {b:?}");
                a = x.kept;
                b = y.kept;
                admits += x.admit as u64;
                sheds += !x.admit as u64;
                seconds += x.second as u64;
                crossings += (end / 1000 != t / 1000) as u64;
                over_cap += (x.kept.2 >= DRDY_VECTOR_CAP_US) as u64;
                // The next edge: at 48 kHz, or after a gap of several slices with no entry.
                let gap = if rnd(50) == 0 { 1000 * (2 + rnd(6)) } else { 21 };
                gaps += (gap > 1000) as u64;
                t = end.max(t + gap);
            }
        }
        assert!(admits > 0 && sheds > 0 && seconds > 0 && crossings > 0 && gaps > 0 && over_cap > 0, "every case met: {admits} {sheds} {seconds} {crossings} {gaps} {over_cap}");
        // Gate's (b): the board stores the slice and the service's time only when the slice
        // changed, and at the leave the vector's time alone otherwise. In the slice kept the admit
        // and the leave give those back as they were, so the skipped stores keep the same state.
        for slice in [0u32, 5, u32::MAX] {
            for svc in [0u32, 1, 499, 500, 1000] {
                for busy in [0u32, 1, 749, 750, 751, 5000] {
                    let (_, s1, v1, b1) = drdy_admit(slice, slice, svc, busy);
                    assert_eq!((s1, v1, b1), (slice, svc, busy), "the admit in the slice kept changes nothing kept");
                    for spent in [0u32, 1, 12, 750] {
                        assert_eq!(drdy_leave(slice, slice, svc, busy, spent), (slice, svc, busy.saturating_add(spent)), "the leave in the slice kept: the vector's time alone");
                    }
                }
            }
        }
    }

    /// Gate's (2): within a slice the cap is judged on the vector's time carried in plus this
    /// slice's own entries, never the carried part alone. drdy_carry's fast path returns the kept
    /// time whole (the slice's entries in it), and in a new slice the carry is taken before the
    /// first entry is judged: nothing is put off, so no entry is admitted that 040ac513 would shed.
    #[test]
    fn the_cap_sees_the_carried_time_and_the_slices_own_entries_at_every_admit_none_put_off() {
        // A slice entered with 500 us carried (1250 kept, one slice gone), then entries of 100 us:
        // the third reaches the cap and the fourth is shed, as 040ac513 sheds it.
        let (mut slice, mut svc, mut busy) = (3u32, 0u32, 1250u32);
        let mut admitted = 0;
        for _ in 0..6 {
            let (ok, s, v, b) = drdy_admit(4, slice, svc, busy);
            assert_eq!((ok, s, v, b), dl1_040ac513::admit(4, slice, svc, busy));
            if ok {
                admitted += 1;
            }
            (slice, svc, busy) = drdy_leave(4, s, v, b, 100);
        }
        assert_eq!(admitted, 3, "500 carried, then 100, 100, 100: the fourth sees 800");
        assert_eq!(drdy_carry(4, 4, 800), 800, "in the slice kept, the whole kept time");
        assert_eq!(drdy_carry(5, 4, 800), 50, "a slice gone: less the cap");
        assert_eq!(drdy_carry(6, 4, 800), 0, "two gone: clamped at 0");
    }

    /// Gate's (3): with no second edge pending nothing is served again in either order, so
    /// skipping the second-block test then is the same decision; with one pending, the cap
    /// decides as before, just under it and at it.
    #[test]
    fn the_second_block_test_is_skipped_only_when_no_second_edge_is_pending() {
        for (busy, entry_us) in [(0u32, 10u32), (700, 49), (700, 50), (749, 0), (750, 0), (740, 9), (740, 10)] {
            let old = |pending: bool| dl1_040ac513::serve_again(busy, entry_us) && pending;
            let new = |pending: bool| pending && drdy_serve_again(busy, entry_us);
            assert!(!new(false) && !old(false), "no second edge: no second block ({busy}, {entry_us})");
            assert_eq!(new(true), old(true), "a second edge: the cap decides ({busy}, {entry_us})");
            assert_eq!(new(true), busy + entry_us < DRDY_VECTOR_CAP_US);
        }
    }

    /// The DWT step (gate's (1) to (3)): the vector's time from the cycle counter. A span of 0
    /// cycles (the counter off or stopped) is the cap, never no time; the rest rounded to the
    /// nearest us at 64 cycles a us; differences taken wrapping across the counter's 2^32.
    #[test]
    fn the_vectors_time_from_the_cycle_counter_is_fail_safe_rounded_and_wraps() {
        const PER_US: u32 = 64;
        assert_eq!(drdy_cycles_us(0, PER_US), u32::MAX, "a stopped counter: the bucket full, not 0");
        let (ok, ..) = drdy_admit(9, 9, 0, drdy_leave(9, 9, 0, 0, drdy_cycles_us(0, PER_US)).2);
        assert!(!ok, "after a stopped span the next edge is shed, as at the cap");
        assert_eq!((drdy_cycles_us(1, PER_US), drdy_cycles_us(31, PER_US), drdy_cycles_us(32, PER_US), drdy_cycles_us(64, PER_US), drdy_cycles_us(705, PER_US)), (0, 0, 1, 1, 11));
        assert_eq!(drdy_cycles_us(u32::MAX, PER_US), u32::MAX / PER_US, "no overflow at the top");
        // Across the wrap: ExtiEnter at 2^32 - 50, ExtiLeave 30 cycles past 0.
        let (enter, leave) = (u32::MAX - 49, 30u32);
        assert_eq!(leave.wrapping_sub(enter), 80);
        assert_eq!(drdy_cycles_us(leave.wrapping_sub(enter), PER_US), 1);
        for k in [1u32, 63, 64, 1000, 64_000, 1 << 20] {
            for at in [0u32, u32::MAX - k / 2, u32::MAX] {
                assert_eq!(at.wrapping_add(k).wrapping_sub(at), k, "a span of {k} cycles from {at}");
            }
        }
    }

    /// Spec 9686ae02 (A3.10, T-A3-83) on the CYCCNT form: a stopped time base latches. A 0-cycle
    /// span fills the bucket; every edge after it is shed, also once spans read true again (the
    /// board holds the bucket full each second while the stop is latched), until a reset, which
    /// starts from an empty bucket; a stop that persists is found again at its first span.
    #[test]
    fn a_stopped_time_base_sheds_every_edge_until_a_reset_and_is_found_again_after_it() {
        const PER_US: u32 = 64;
        let (mut slice, mut svc, mut busy) = (10u32, 0u32, 0u32);
        // Normal: admitted.
        let (ok, s, v, b) = drdy_admit(10, slice, svc, busy);
        assert!(ok);
        (slice, svc, busy) = drdy_leave(10, s, v, b, drdy_cycles_us(700, PER_US));
        // The stop: one 0-cycle span.
        (slice, svc, busy) = drdy_leave(10, slice, svc, busy, drdy_cycles_us(0, PER_US));
        assert_eq!(busy, u32::MAX);
        let mut shed = 0;
        for k in 0..10_000u32 {
            let now = 11 + k / 48;
            // The board's 1 s hold (rx::dl1_report) keeps it full; spans read true again from the
            // 100th edge on.
            if k % 48_000 == 0 {
                busy = u32::MAX;
            }
            let (ok, s, v, b) = drdy_admit(now, slice, svc, busy);
            shed += !ok as u32;
            let cycles = if k < 100 { 0 } else { 700 };
            (slice, svc, busy) = drdy_leave(now, s, v, b, drdy_cycles_us(cycles, PER_US));
        }
        assert_eq!(shed, 10_000, "every edge shed until a reset, the counter running again or not");
        // A reset: empty again, admitted; a stop that persists is found at its first span.
        let (ok, s, v, b) = drdy_admit(0, 0, 0, 0);
        assert!(ok, "after a reset: served");
        let (_, _, b) = drdy_leave(0, s, v, b, drdy_cycles_us(0, PER_US));
        assert_eq!(b, u32::MAX, "found again after the start");
    }

    /// The DWT step's differential test (gate's (1)): 040ac513's accounting timed on TIM6 and this
    /// one timed on the cycle counter, side by side over generated entries on one true clock of
    /// core cycles (slices from the backstop's 1 ms in both): each entry's time differs by at most
    /// 1 us (TIM6's whole-us difference against the cycles rounded), the vector's kept time by at
    /// most 1 us an entry since both buckets were last empty, and an admit or second-block decision differs
    /// only where one side's time is that close to the budget or the cap.
    #[test]
    fn the_cycle_counted_vector_decides_as_the_tim6_counted_one_within_its_rounding() {
        use dl1_040ac513 as o;
        const PER_US: u64 = 64;
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut entries, mut differ, mut storms) = (0u64, 0u64, 0u64);
        for run in 0..200u64 {
            let mut c: u64 = rnd(64_000_000);
            let (mut a, mut b) = ((0u32, 0u32, 0u32), (0u32, 0u32, 0u32));
            let mut since_carry = 0u32;
            let storm = run % 4 == 3;
            storms += storm as u64;
            for _ in 0..2000 {
                let slice = |c: u64| (c / (PER_US * 1000)) as u32;
                let tim = |c: u64| ((c / PER_US) % 1000) as u32;
                // Under 1 ms an entry (TIM6's wrap): a storm's entries 470 to 985 us.
                let cost = if storm { 30_000 + rnd(33_000) } else { 300 + rnd(1200) };
                let (enter, leave) = (c, c + cost);
                let (ok_a, sa, va, ba) = o::admit(slice(enter), a.0, a.1, a.2);
                let (ok_b, sb, vb, bb) = drdy_admit(slice(enter), b.0, b.1, b.2);
                // The rounding adds up from the last time both buckets were empty.
                if ba == 0 && bb == 0 {
                    since_carry = 0;
                }
                since_carry += 1;
                let close = |x: u32, lim: u32| x.abs_diff(lim) <= since_carry + 1;
                if ok_a != ok_b {
                    differ += 1;
                    assert!(close(ba, DRDY_VECTOR_CAP_US) || close(bb, DRDY_VECTOR_CAP_US), "an admit differs only at the cap: {ba} {bb}");
                }
                let spent_a = o::spent_us(tim(enter), tim(leave));
                let spent_b = drdy_cycles_us((leave - enter) as u32, PER_US as u32);
                assert!(spent_a.abs_diff(spent_b) <= 1, "{cost} cycles: TIM6 {spent_a} us, cycles {spent_b} us");
                a = o::leave(slice(leave), sa, va, ba, spent_a);
                b = drdy_leave(slice(leave), sb, vb, bb, spent_b);
                assert_eq!((a.0, a.1), (b.0, b.1), "the slice and the service's time (on TIM6 in both)");
                assert!(a.2.abs_diff(b.2) <= since_carry + 1 || a.2.min(b.2) >= DRDY_VECTOR_CAP_US, "the vector's kept time within the slice's rounding: {} {}", a.2, b.2);
                entries += 1;
                c = leave + if rnd(40) == 0 { 64_000 * (1 + rnd(5)) } else { 1344 };
            }
        }
        assert!(entries > 0 && storms > 0, "{entries} entries, {storms} storm runs");
        assert!(differ * 100 < entries, "decisions differ in under 1 % of entries, each at the cap: {differ} of {entries}");
        // An entry of 1 ms or more: TIM6's counter wraps each ms, so 040ac513 read it short by
        // whole ms (1029 us as 29); the cycle counter reads it whole, so the cap sees it.
        for us in [1_000u64, 1_029, 1_500, 2_999] {
            let (enter, leave) = (12_345u64, 12_345 + us * PER_US);
            let tim = |c: u64| ((c / PER_US) % 1000) as u32;
            assert!(o::spent_us(tim(enter), tim(leave)) < 1_000, "TIM6 reads {us} us short");
            assert_eq!(drdy_cycles_us((leave - enter) as u32, PER_US as u32), us as u32, "the cycles read {us} us whole");
        }
    }

    /// Gate's (6) for 99e5f0af: with the reader off (n 0, a stop under way) a pending edge is
    /// cleared at the first look, not served, before the second block's test is reached (rx.rs:
    /// the test is under `serve`); a second edge then is cleared the same way.
    #[test]
    fn with_the_reader_off_a_pending_edge_is_cleared_unserved_before_any_cap_test() {
        assert_eq!(drdy_first(true, false), (false, true), "pending, reader off: cleared, not served");
        assert_eq!(drdy_first(false, false), (false, false));
        assert_eq!(drdy_first(true, true), (true, true));
    }

    /// emu-ddc0's costs at 192 kS/s (4 samples a DRDY), counted on its images (.work
    /// drdy_count.py: one instruction a cycle, the emulator's identity read at each entry; the
    /// costliest counting build: release reads no DRDY, its line masked). This commit's: an
    /// on-time take 745 instructions from the vector's first to its return, a shed entry 153, the
    /// service count's span 583 (its TIM6 reads at 83 and 666). 987f7d80's: 663, 142 (e7793681's
    /// shed path) and 574 (its reads at 47 and 621).
    const EMU_DDC0_NOW: Cost = Cost { serve: 745, shed: 153, service: 583 };
    /// This build's shed entry, instructions (cycles at one a cycle), from its static count
    /// (.work drdy_count_times.py on its emu-ddc0 slot A image, the watch running, so the
    /// shed-loss count's DrdyWatch::shed and RING.push_lost are in it): the CYCCNT line's 167.
    const SHED_ENTRY: u64 = 167;
    /// The radio's factor on the shed path, stated, not measured (flash and peripheral wait
    /// states: the EXTI, DWT or TIM6 and GPIO accesses, the ring's and the watch's RAM): 3/2,
    /// until the measurement build's bench check measures it. The floor below is the lowest over
    /// SHED_ENTRY to SHED_ENTRY x 3/2.
    const RADIO_FACTOR: (u64, u64) = (3, 2);
    /// The 900-us-entry storm's floor, per mille of every 8 ms to thread mode: the lowest the
    /// sweep finds over this build's shed costs (16.81 % on the CYCCNT line, 167 to 250), taken
    /// down to whole per mille. Item 8's (f) duty (tb) is set to it.
    const FLOOR_8MS_PERMILLE: u64 = 168;
    const EMU_DDC0_987F: Cost = Cost { serve: 663, shed: 142, service: 574 };
    /// The emulator's time against its instruction count, as 987f7d80's T-B10-56 shows it: 13.6 %
    /// shed by a service count of 574 instructions, 500/0.864 = 579 us a ms against 430 counted at
    /// one a cycle: about 1.35.
    const EMU_TIME: (u64, u64) = (135, 100);

    /// Gate 532 on (a), its conditions (1) and (2): at 192 kS/s with emu-ddc0's costs, at 48 kHz
    /// and at the 10 % DRDY tolerance, at one instruction a cycle and at the emulator's time, the
    /// service count sheds as on 987f7d80 and the vector's time never reaches its cap, so the cap
    /// sheds nothing (emu's T-B10-56 and -57 on e7793681: 25.2 % lost with the vector against the
    /// 500 us, 13.6 % on 987f7d80, the budget 18 %).
    #[test]
    fn at_192_ksps_the_service_count_sheds_as_on_987f7d80_and_the_vector_stays_under_its_cap_t_b10_56() {
        let emu = |c: Cost| c.scaled(EMU_TIME.0, EMU_TIME.1);
        // (DRDY rate, costs now, costs on 987f7d80, the vector's largest time kept, us, at most;
        // the shed share now and on 987f7d80, per mille, and how far apart they may be).
        for (hz, now, old, busy_max, shed, shed_old, apart) in [
            (48_000u64, EMU_DDC0_NOW, EMU_DDC0_987F, 545u32, 0i64, 0i64, 0i64),
            (52_800, EMU_DDC0_NOW, EMU_DDC0_987F, 620, 0, 0, 0),
            (48_000, emu(EMU_DDC0_NOW), emu(EMU_DDC0_987F), 680, 125, 125, 5),
            (52_800, emu(EMU_DDC0_NOW), emu(EMU_DDC0_987F), 690, 223, 204, 20),
        ] {
            let r = model(Count::Both, now, hz, 200);
            let o = model(Count::Service, old, hz, 200);
            let share = |r: &Run| (r.shed * 1000 / (r.served + r.shed)) as i64;
            let at = format!("{hz} Hz, take {} cycles", now.serve);
            assert_eq!(r.cap_shed, 0, "{at}: the cap sheds nothing");
            assert!(r.busy_max <= busy_max && busy_max < DRDY_VECTOR_CAP_US, "{at}: the vector's time {} us, under the cap {}", r.busy_max, DRDY_VECTOR_CAP_US);
            assert!((share(&r) - shed).abs() <= 2 && (share(&o) - shed_old).abs() <= 2, "{at}: shed {} and {} per mille", share(&r), share(&o));
            assert!((share(&r) - share(&o)).abs() <= apart, "{at}: shed {} per mille, {} on 987f7d80", share(&r), share(&o));
            assert!(share(&r) <= 180 || hz != 48_000, "{at}: T-B6-09's 18 % at 48 kHz");
        }
        // The margins under the cap: at the emulator's time 750 - 680 = 70 us at 48 kHz, 60 at
        // 52.8 kHz; at one instruction a cycle 205 and 130. The release image reads no DRDY (the
        // line masked, no permit): its entries are line 13's alone, far under both.
    }

    #[test]
    fn dl1_counts_the_whole_vector_so_a_drdy_storm_at_48_khz_leaves_thread_mode_its_share_t_b6_09() {
        // emu's T-B6-09 on 987f7d80 (kd, armed): every sample for 2 ms inside EXTI15_10 at 48 kHz,
        // serves and late losses, the IWDG's reset. Here a block costs more than a period (1 400
        // cycles against 1 333) and a shed entry 400 (far above the 153 counted); only 300 cycles
        // of a serve lie in the service count.
        let c = Cost { serve: 1_400, shed: 400, service: 300 };
        let old = model(Count::Service, c, 48_000, 20);
        assert!(old.thread[2..].iter().all(|&c| c == 0), "the service count alone: thread mode never runs: {:?}", old.thread);
        let r = model(Count::Both, c, 48_000, 20);
        // The floor: 1 ms less the cap and one entry's two blocks past it (gate 532's (3): from
        // 10 % to the cap's share less that entry).
        let floor = 64_000 - DRDY_VECTOR_CAP_US as u64 * 64 - 2 * (c.serve + 22);
        assert!(floor >= 64_000 / 5, "the floor is 20 % of a ms at least: {floor}");
        for (i, &t) in r.thread.iter().enumerate().skip(1) {
            assert!(t >= floor, "slice {i}: {t} cycles to thread mode, floor {floor}: {:?}", r.thread);
        }
        // Over every 4 and 8 ms, at least 23 %: about the cap's 25 %.
        for len in [4usize, 8] {
            for w in r.thread[1..].windows(len) {
                let sum: u64 = w.iter().sum();
                assert!(sum >= len as u64 * 64_000 * 23 / 100, "{sum} in {len} ms: {:?}", r.thread);
            }
        }
        // Gate on the shed-loss count (DrdyWatch::shed, RING.push_lost): the same floor and shares
        // over this build's shed costs, from its static count to the radio's stated factor on it,
        // and at 040ac513's 153 they were judged with.
        for shed in core::iter::once(153u64).chain(SHED_ENTRY..=SHED_ENTRY * RADIO_FACTOR.0 / RADIO_FACTOR.1) {
            let c = Cost { shed, ..c };
            let r = model(Count::Both, c, 48_000, 20);
            let floor = 64_000 - DRDY_VECTOR_CAP_US as u64 * 64 - 2 * (c.serve + 22);
            for (i, &t) in r.thread.iter().enumerate().skip(1) {
                assert!(t >= floor, "shed {shed}, slice {i}: {t} cycles, floor {floor}: {:?}", r.thread);
            }
            for len in [4usize, 8] {
                for w in r.thread[1..].windows(len) {
                    let sum: u64 = w.iter().sum();
                    assert!(sum >= len as u64 * 64_000 * 23 / 100, "shed {shed}: {sum} in {len} ms: {:?}", r.thread);
                }
            }
        }
        // Normal streaming (a block about 10 % of a period): nothing shed.
        let calm = model(Count::Both, Cost { serve: 130, shed: 400, service: 100 }, 48_000, 10);
        assert_eq!(calm.shed, 0);
        assert!(calm.thread[1..].iter().all(|&c| c > 64_000 * 85 / 100), "{:?}", calm.thread);
        // The leave: within a slice the vector's time adds up; carried to the next, less the cap;
        // the service's 0 in a new slice.
        assert_eq!(drdy_leave(5, 5, 300, 480, 30), (5, 300, 510));
        assert_eq!(drdy_leave(6, 5, 300, 480, 30), (6, 0, 30));
        assert_eq!(drdy_leave(6, 5, 300, 900, 30), (6, 0, 180));
        assert_eq!(drdy_leave(5, 5, 0, u32::MAX, 30), (5, 0, u32::MAX));
    }

    #[test]
    fn an_entry_dearer_than_the_cap_is_paid_for_by_sheds_after_it_so_thread_mode_keeps_its_share_t_b6_09() {
        // emu's T-B6-09 on 987f7d80, its snapshot: one entry about 900 us, entered about once per
        // 0.9 ms, back to back; each the first of its slice, admitted at 0 by 52fcfaa7 too. A
        // block here costs 900 us (57 600 cycles), more than the cap; a shed entry 400 or 100.
        let per_slice = model(Count::WholePerSlice, Cost { serve: 57_600, shed: 400, service: 0 }, 48_000, 40);
        let starved: u64 = per_slice.thread[2..].iter().sum();
        assert!(starved < 38 * 64_000 / 4, "as on 52fcfaa7: thread mode under a quarter: {:?}", per_slice.thread);
        // Thread mode keeps at least 19 % of every 8 ms at shed entries of 400 and 100 cycles
        // (gate 532's (3); 35 % with the 500 us carried): a block past the cap is paid for at 750
        // us a slice, so one comes about every 1.2 ms and the cap's 25 % is reached only over
        // longer windows; a slice alone may hold a block whole. Each shed's time counts into the
        // bucket, so between about 120 and 282 cycles a shed the 900 us entries come back sooner
        // and the share dips below 19 % (153, 040ac513's: 18.4 %): at this build's costs the floor
        // is FLOOR_8MS_PERMILLE, the lowest over its sweep (gate: (x), the floor as measured).
        for shed in [400u64, 100] {
            let run = model(Count::Both, Cost { serve: 57_600, shed, service: 0 }, 48_000, 40);
            for w in run.thread[2..].windows(8) {
                let sum: u64 = w.iter().sum();
                assert!(sum >= 8 * 64_000 * 19 / 100, "shed {shed}: {sum} in 8 ms: {:?}", run.thread);
            }
            // No gap longer than one block, its entry's frame and two shed entries: the second
            // block is never read past the cap (drdy_serve_again).
            assert!(run.gap_max <= 57_600 + 2 * (shed + 22) + 22, "shed {shed}: gap {} cycles", run.gap_max);
        }
        let mut lowest = u64::MAX;
        for shed in SHED_ENTRY..=SHED_ENTRY * RADIO_FACTOR.0 / RADIO_FACTOR.1 {
            let run = model(Count::Both, Cost { serve: 57_600, shed, service: 0 }, 48_000, 40);
            for w in run.thread[2..].windows(8) {
                let sum: u64 = w.iter().sum();
                assert!(sum * 1_000 >= 8 * 64_000 * FLOOR_8MS_PERMILLE, "shed {shed}: {sum} in 8 ms, under {FLOOR_8MS_PERMILLE} per mille: {:?}", run.thread);
                lowest = lowest.min(sum * 1_000 / (8 * 64_000));
            }
            assert!(run.gap_max <= 57_600 + 2 * (shed + 22) + 22, "shed {shed}: gap {} cycles", run.gap_max);
        }
        assert_eq!(lowest, FLOOR_8MS_PERMILLE, "the floor is the sweep's lowest, not a margin under it");
        // The carry: the vector's debt less the cap for each slice gone, never below 0, and a
        // counter that went back counts as many slices gone.
        assert_eq!((drdy_carry(7, 7, 900), drdy_carry(8, 7, 900), drdy_carry(9, 7, 900)), (900, 150, 0));
        assert_eq!(drdy_carry(6, 7, 900), 0);
        assert_eq!(drdy_admit(8, 7, 450, 1_200), (true, 8, 0, 450), "under the cap once paid down to it; the service from 0");
        assert_eq!(drdy_admit(8, 7, 0, 1_500), (false, 8, 0, 750));
        // The second block: only while the entry's time and the admitted time stay under the cap.
        assert!(drdy_serve_again(0, 749) && !drdy_serve_again(0, 750) && !drdy_serve_again(650, 100) && drdy_serve_again(650, 99));
        assert!(!drdy_serve_again(u32::MAX, 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_d0_d7_direction_changes_bits_0_to_15_only_every_other_bit_kept_on_all_32() {
        // fw-m4's R1 note (coordinator, 10 Dec): one MODER read-modify-write each way. Every bit
        // 16-31 (PE8-PE15: CMD, STB, DRDY and the rest) comes through exactly; bits 0-15 become
        // 01 per pin (output) or 00 (input).
        let mut patterns = std::vec![0u32, u32::MAX, 0xA5A5_A5A5, 0x5A5A_5A5A, 0x0001_5555, 0xFFFF_0000];
        for b in 0..32 {
            patterns.push(1 << b);
            patterns.push(!(1u32 << b));
        }
        for m in patterns {
            let (o, i) = (moder_d0_d7_out(m), moder_d0_d7_in(m));
            for b in 16..32 {
                assert_eq!(o >> b & 1, m >> b & 1, "out: bit {b} of {m:#010x} kept");
                assert_eq!(i >> b & 1, m >> b & 1, "in: bit {b} of {m:#010x} kept");
            }
            for pin in 0..8 {
                assert_eq!(o >> (2 * pin) & 0b11, 0b01, "out: PE{pin} an output, from {m:#010x}");
                assert_eq!(i >> (2 * pin) & 0b11, 0b00, "in: PE{pin} an input, from {m:#010x}");
            }
        }
    }

    /// EXTI line 10 for the test below: the CPU pending bit is set by an edge only while the line
    /// is unmasked ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144; emu's model alike), one bit
    /// per line (an edge while it is set merges).
    struct Line10 {
        pr: bool,
        imr: bool,
        served: u32,
    }

    impl Line10 {
        fn edge(&mut self) {
            if self.imr {
                self.pr = true;
            }
        }
        /// One EXTI15_10 entry as rx.rs DrdyHandler and net.rs Ch394IntHandler make it: up to
        /// DRDY_SERVES_PER_ENTRY services, `edges_during[k]` edges during service k, then the INT#
        /// handler on PR1 (line 13 only). IMR1 is never written.
        fn entry(&mut self, edges_during: &[u32], int_pr: &mut u32) {
            for k in 0..DRDY_SERVES_PER_ENTRY {
                let (serve, clear) = drdy_first(self.pr, true);
                if clear {
                    self.pr = false;
                }
                if !serve {
                    break;
                }
                self.served += 1;
                for _ in 0..edges_during.get(k as usize).copied().unwrap_or(0) {
                    self.edge();
                }
            }
            if ch394_int_pending(*int_pr) {
                *int_pr &= !ch394_int_clear_word();
            }
        }
    }

    #[test]
    fn every_drdy_edge_is_served_line_10_is_never_masked_and_at_most_two_per_entry_m1() {
        let mut int_pr = 0;
        // One edge: served once, nothing left.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (1, false, true));
        // A second edge during the first service: served in the same entry.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[1], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (2, false, true));
        // A third during the second service: left pending, the next entry serves it.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[1, 1], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (2, true, true), "pending for the next entry");
        l.entry(&[], &mut int_pr);
        assert_eq!((l.served, l.pr), (3, false));
        // Two edges in one service merge (one bit): served once more, not twice.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[2], &mut int_pr);
        assert_eq!(l.served, 2, "a merge, as on the chip");
        // The INT# on line 13 in the same entry: its bit cleared, line 10's untouched.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        int_pr = 1 << 13 | 1 << 10;
        l.entry(&[], &mut int_pr);
        assert_eq!(int_pr, 1 << 10, "the INT# handler clears line 13 only");
        assert!(l.imr, "no handler on the vector masks line 10");
        // Reader off: nothing served, a stray pending bit cleared.
        assert_eq!(drdy_first(true, false), (false, true));
        assert_eq!(drdy_first(false, true), (false, false));
        assert_eq!(DRDY_SERVES_PER_ENTRY, 2);
    }

    #[test]
    fn the_ch394_int_handler_acts_on_line_13_alone_m1() {
        assert_eq!(ch394_int_clear_word(), 1 << 13);
        assert_eq!(ch394_int_clear_word() & 1 << 10, 0, "never line 10's bit");
        for line in 0..32 {
            assert_eq!(ch394_int_pending(1 << line), line == 13, "line {line}");
        }
        assert!(ch394_int_pending(0xFFFF_FFFF));
        assert!(!ch394_int_pending(!(1 << 13)));
    }

    #[test]
    fn the_d0_d7_bsrr_word_sets_or_resets_each_data_pin_by_its_bit_and_no_other_pin() {
        // For every byte: the word the former per-pin loop built (set bit n if bit n is 1, else
        // reset bit 16 + n), and no bit outside 0-7 and 16-23.
        for byte in 0..=255u8 {
            let mut want = 0u32;
            for n in 0..8 {
                want |= if byte & (1 << n) != 0 { 1 << n } else { 1 << (16 + n) };
            }
            let w = bsrr_d0_d7(byte);
            assert_eq!(w, want, "byte {byte:#04x}");
            assert_eq!(w & !0x00FF_00FF, 0, "byte {byte:#04x}: only PE0-PE7");
        }
    }

    #[test]
    fn the_permits_waits_are_its_parameters_in_core_cycles_as_the_board_counted_them() {
        // The same rounding as the board's former wait_ns: ns * 64 MHz / 1e9 + 1.
        assert_eq!(wait_cycles(0), 1);
        assert_eq!(wait_cycles(15), 1);
        assert_eq!(wait_cycles(16), 2);
        assert_eq!(wait_cycles(1_000), 65);
        assert_eq!(wait_cycles(u32::MAX), ((u32::MAX as u64 * 64_000_000) / 1_000_000_000 + 1) as u32);
        let p = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 30, strobe_ns: 100, turnaround_ns: 1_000, drdy_rising: true };
        assert_eq!(BusWaits::of(&p), BusWaits { setup: 2, strobe: 7, turnaround: 65 });
        assert_eq!(EMULATOR_PERMIT, EMULATOR.map(|e| (e, BusWaits::of(&e))));
        assert_eq!(CLEARED_PERMIT, None);
    }

    #[cfg(feature = "emulator-fpga-bus")]
    std::thread_local! {
        /// The word `identity_word` reads in this module's host tests, per test thread.
        pub(super) static HOST_IDENTITY: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
    }

    /// The emulator DDC0 build's own path (feature emulator-fpga-bus; 0134 (a) item 3): `permit`
    /// opens with EMULATOR only while the emulator's identity reads; the Main's 0 keeps it closed.
    /// (The mutation sweep of 25b5f69d: `permit`'s body as `None` survived without it.)
    #[cfg(feature = "emulator-fpga-bus")]
    #[test]
    fn permit_opens_with_the_emulators_identity_only_in_the_emulator_ddc0_build_0134() {
        HOST_IDENTITY.with(|c| c.set(crate::emu_keys::IDENTITY));
        assert_eq!(permit().map(|p| p.params), EMULATOR, "open, with the emulator's parameters");
        // with_permit (the DRDY interrupt's): the same answer, the identity read at each call.
        assert_eq!(with_permit(|p| p.params), EMULATOR, "lent, with the emulator's parameters");
        assert_eq!(with_permit(|p| p.waits), Some(BUILD_WAITS));
        CLOSED.closed.store(false, core::sync::atomic::Ordering::Relaxed);
        HOST_IDENTITY.with(|c| c.set(0));
        assert!(permit().is_none(), "closed with the Main's 0");
        assert!(with_permit(|_| ()).is_none(), "not lent with the Main's 0, at the very next call");
        assert!(CLOSED.closed.load(core::sync::atomic::Ordering::Relaxed), "the closed report set");
        HOST_IDENTITY.with(|c| c.set(crate::emu_keys::IDENTITY));
        assert!(with_permit(|_| ()).is_some(), "lent again once the identity reads true: nothing kept across calls");
        HOST_IDENTITY.with(|c| c.set(0));
    }

    #[test]
    fn the_emulator_ddc0_permit_needs_its_parameters_and_the_emulators_identity_0134() {
        // 0134 (a) items 2 and 3. The test values below are only this test's.
        let params = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 1, strobe_ns: 1, turnaround_ns: 1, drdy_rising: true };
        // A report of this test's own (the build's is shared with every caller of permit).
        let report = ClosedReport::new();
        // No parameters: no read at all.
        assert!(emulator_permit(None, || panic!("no identity read without parameters"), &report).is_none());
        assert!(!report.first(), "nothing to log: the gate is closed by its parameters");
        // The Main reads 0 there ([HIS] HIS 10), and any other word: closed, logged once.
        for word in [0, 1, crate::emu_keys::IDENTITY ^ 1, u32::MAX] {
            assert!(emulator_permit(Some((params, BusWaits::of(&params))), || word, &report).is_none(), "{word:#x}");
        }
        assert!(report.first(), "logged");
        assert!(!report.first(), "once per start, not once per DRDY");
        // The emulator's identity: open, with the parameters given.
        assert_eq!(emulator_permit(Some((params, BusWaits::of(&params))), || crate::emu_keys::IDENTITY, &report).map(|p| p.params), Some(params));
        // The emulator's parameters (0134 H1): active-high strobes, DRDY rising, no timing.
        assert_eq!(EMULATOR, Some(BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true }));
    }

    /// B2.3 "during flash work" (HIS 80 F4-Q1): the hold's inactive level is low only with both
    /// strobes active-high; every parameter set of a permit is so (asserted at build time).
    #[test]
    fn the_flash_hold_level_low_only_with_f4_q1_s_polarity_and_every_permit_s_set_has_it_b2_3() {
        let p = |s, c| BusParams { strobe_active_high: s, cmd_active_high: c, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true };
        assert!(flash_hold_level_low(&p(true, true)));
        assert!(!flash_hold_level_low(&p(false, true)) && !flash_hold_level_low(&p(true, false)) && !flash_hold_level_low(&p(false, false)));
        assert!(EMULATOR.is_some_and(|e| flash_hold_level_low(&e)));
        assert!(CLEARED.is_none_or(|c| flash_hold_level_low(&c)));
    }

    /// P2-1: the board counts its waits from BUILD_WAITS at build time, so every permit of the
    /// build must carry the same waits. In the emulator DDC0 build they are EMULATOR's; in every
    /// other build CLEARED's, and while that is None the longest.
    #[test]
    fn the_build_waits_are_the_waits_of_every_permit_of_this_build_p2_1() {
        #[cfg(feature = "emulator-fpga-bus")]
        {
            assert_eq!(BUILD_WAITS, BusWaits::of(&EMULATOR.unwrap()));
            assert_eq!(BUILD_WAITS, BusWaits { setup: 1, strobe: 1, turnaround: 1 });
            HOST_IDENTITY.with(|c| c.set(crate::emu_keys::IDENTITY));
            assert_eq!(permit().map(|p| p.waits), Some(BUILD_WAITS));
            HOST_IDENTITY.with(|c| c.set(0));
        }
        #[cfg(not(feature = "emulator-fpga-bus"))]
        {
            assert_eq!(BUILD_WAITS, CLEARED.map_or(BusWaits { setup: u32::MAX, strobe: u32::MAX, turnaround: u32::MAX }, |c| BusWaits::of(&c)));
            if let Some(p) = permit() {
                assert_eq!(p.waits, BUILD_WAITS);
            }
        }
    }

    /// P2-2: the unrolled read makes the same bus cycles in the same order as a loop over the
    /// bytes, and puts each latched byte where that loop would, for every length 0 to 48 (up to
    /// eight samples, the most a DRDY brings), split anywhere as a ring wrap splits it.
    #[test]
    fn the_unrolled_read_is_the_byte_loops_bus_sequence_for_0_to_48_bytes_p2_2() {
        use std::cell::{Cell, RefCell};
        #[derive(Debug, PartialEq, Clone, Copy)]
        enum Op {
            On,
            Latch(u8),
            Off,
        }
        struct Rec {
            ops: RefCell<Vec<Op>>,
            next: Cell<u8>,
        }
        impl ReadCycle for Rec {
            fn strobe_on(&self) {
                self.ops.borrow_mut().push(Op::On);
            }
            fn latch(&self) -> u8 {
                let v = self.next.get();
                self.next.set(v.wrapping_mul(29).wrapping_add(7));
                self.ops.borrow_mut().push(Op::Latch(v));
                v
            }
            fn strobe_off(&self) {
                self.ops.borrow_mut().push(Op::Off);
            }
        }
        let rec = || Rec { ops: RefCell::new(Vec::new()), next: Cell::new(3) };
        for n in 0..=48usize {
            for split in 0..=n {
                let r = rec();
                let mut out = vec![0xEEu8; n];
                let (x, y) = out.split_at_mut(split);
                read_bytes(&r, x);
                read_bytes(&r, y);
                // The reference: a plain loop over the bytes, as Bus::read was.
                let reference = rec();
                let mut want = vec![0xEEu8; n];
                for b in want.iter_mut() {
                    reference.strobe_on();
                    *b = reference.latch();
                    reference.strobe_off();
                }
                assert_eq!(*r.ops.borrow(), *reference.ops.borrow(), "n {n} split {split}");
                assert_eq!(out, want, "n {n} split {split}");
                assert_eq!(r.ops.borrow().len(), 3 * n);
            }
        }
        assert_eq!(SAMPLE_STROBES, 6);
    }

    #[test]
    fn bsrr_pin_sets_or_resets_one_pin() {
        for n in 0..16 {
            assert_eq!(bsrr_pin(n, true), 1 << n);
            assert_eq!(bsrr_pin(n, false), 1 << (n + 16));
        }
        assert_eq!(bsrr_pin(9, true), 0x0000_0200);
        assert_eq!(bsrr_pin(9, false), 0x0200_0000);
    }

    #[test]
    fn gate_holds_by_default() {
        assert_eq!(CLEARED, None);
        // EMULATOR exists only in the emulator DDC0 build and its host tests; without
        // emulator-fpga-bus permit() takes CLEARED alone.
        assert!(permit().is_none(), "no FPGA bus permit may exist in this build");
        assert!(with_permit(|_| ()).is_none(), "nor lent: with_permit is CLEARED's, None");
    }

    #[test]
    fn forbidden_commands_are_not_sendable() {
        for c in [Command::Loopback, Command::Config, Command::Status, Command::RxIq, Command::Version] {
            assert!(!FORBIDDEN_COMMANDS.contains(&c.code()), "{c:?}");
        }
        // The mask the board checks is exactly the list (0149 (a1), lever (iv)).
        for code in 0u8..=0xFF {
            assert_eq!(forbidden_command(code), FORBIDDEN_COMMANDS.contains(&code), "{code:#x}");
        }
        // TX I&Q (0x03) is not in the list either: no TX path in this build.
        for code in 0u8..=0xFF {
            if FORBIDDEN_COMMANDS.contains(&code) {
                assert!(![0x00, 0x01, 0x02, 0x04, 0x08].contains(&code));
            }
        }
    }
}
