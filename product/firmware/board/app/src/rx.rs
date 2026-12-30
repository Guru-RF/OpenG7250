// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The DDC0 samples on DRDY (PE10; B6, [HIS] HIS 80): the interrupt reads one DRDY's samples
//! with command 0x04 into a ring, and the P2 tick takes them, packs and sends them (p2.rs).
//!
//! DRDY comes at about 48 kHz at every rate (HIS 80: 8, 4, 2 or 1 samples per DRDY at 384,
//! 192, 96, 48 kS/s), too fast for the tick. The reader is on only while the P2 tick says so
//! (`start`), which needs the bus permit: none exists in this build, so the line stays masked
//! and the handler returns at once. The bus timing is the permit's (BusParams).

use core::sync::atomic::{AtomicU8, Ordering};
use g7250_radio::ddc::{DrdyWatch, Ring, Service, MAX_PER_DRDY, RING_SAMPLES, SAMPLE_BYTES};

/// Ring size: `ddc::RING_SAMPLES` (its tests check it against the DRDY rate and tick gap).
pub const RING_BYTES: usize = RING_SAMPLES * SAMPLE_BYTES;

/// Zero the DTCM section (`.dtcm`, memory-slot-*.x) with word stores. Called first thing in
/// main, before any interrupt is enabled and before anything uses the ring or the DUC FIFO: the
/// section is NOLOAD, and an all-zero `Ring` is `Ring::new()` (ddc tests), all-zero bytes are an
/// empty `DucFifo` (duc_fifo tests) and an empty forward-power window (fwd_window). Word stores also leave every
/// word with a valid ECC before the reader writes it byte by byte (RM0468: TCM ECC).
pub fn clear_dtcm() {
    unsafe extern "C" {
        static mut __sdtcm: u32;
        static mut __edtcm: u32;
    }
    let mut p = &raw mut __sdtcm;
    let end = &raw mut __edtcm;
    while p < end {
        // SAFETY: inside the .dtcm section the linker script gives; nothing uses it yet.
        unsafe {
            p.write_volatile(0);
            p = p.add(1);
        }
    }
}

/// Producer: the DRDY interrupt. Consumer: the P2 tick. In DTCM (CPU only, no DMA reaches
/// it), out of the AXI RAM that holds the stack; zeroed at start by `clear_dtcm`. Kept in
/// every build (`#[used]`, KEEP in the linker script), also while no bus permit exists and
/// nothing reaches it, so that its place and size are checked now and not first in the
/// permit build (board check-dtcm.py).
#[used]
#[unsafe(link_section = ".dtcm")]
pub static RING: Ring<RING_BYTES> = Ring::new();
/// Samples per DRDY at the rate of the frame in force; 0: the reader is off.
static PER_DRDY: AtomicU8 = AtomicU8::new(0);
/// The handler's own count of late services ([HIS] HIS 80, F4-Q6; ddc::DrdyWatch).
static WATCH: DrdyWatch = DrdyWatch::new();

/// Turn the reader on for `per_drdy` samples per DRDY (after the frame for that rate is
/// written), with the bus open.
pub fn start(bus: &crate::fpga::Bus, per_drdy: usize) {
    cortex_m::interrupt::free(|_| {
        PER_DRDY.store(per_drdy.min(MAX_PER_DRDY) as u8, Ordering::Relaxed);
        WATCH.restart();
        bus.drdy_irq(true);
    });
}

/// Turn the reader off; the line is masked.
pub fn stop(bus: &crate::fpga::Bus) {
    cortex_m::interrupt::free(|_| {
        PER_DRDY.store(0, Ordering::Relaxed);
        bus.drdy_irq(false);
    });
}

pub fn on() -> bool {
    PER_DRDY.load(Ordering::Relaxed) != 0
}

/// Late DRDY services since power-on (HIS 80, F4-Q6: firmware counts its own): Table M-6
/// rx_late (decision 0130; net.rs copies it into GET_STATS).
pub fn late_services() -> u32 {
    WATCH.late_services()
}

/// The longest time between two DRDY services of one run since power-on, µs: GET_STATS
/// drdy_gap_max_us (ddc::DrdyWatch::gap_max_us; net.rs copies it).
pub fn gap_max_us() -> u32 {
    WATCH.gap_max_us()
}

/// The DRDY handler's read buffer: one DRDY's samples at the largest rate.
static mut READ: [u8; MAX_PER_DRDY * SAMPLE_BYTES] = [0; MAX_PER_DRDY * SAMPLE_BYTES];

/// Bound first to EXTI15_10 (net.rs, after the load line's ExtiEnter): line 10 is taken by its
/// pending bit, cleared here, and served, up to DRDY_SERVES_PER_ENTRY times an entry, so an edge
/// during a service is served in the same entry; one after that stays pending and the vector is
/// entered again. No handler on this vector masks line 10 (keyed 48's M1: embassy's EXTI handler,
/// which masked every line it found pending, is no longer bound; the CH394 INT# has its own,
/// net.rs Ch394IntHandler, on line 13 only). An edge on a masked line sets no pending bit and is
/// lost ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144), so the line is never masked while
/// the reader is on (fpga_gate::drdy_first, host-tested).
pub struct DrdyHandler;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for DrdyHandler {
    unsafe fn on_interrupt() {
        // The permit lent for this entry only (fpga_gate::with_permit: no copy of it an entry;
        // in the emulator DDC0 build the identity read at every entry).
        // SAFETY: drdy_entry's only caller is this handler, which does not nest with itself.
        if g7250_safety::fpga_gate::with_permit(|permit| unsafe { drdy_entry(permit) }).is_none() {
            // No permit with the reader on cannot happen (fpga_gate::drdy_first's doc); were it
            // so, line 10's pending bit is cleared without the bus (an EXTI register, write 1 to
            // clear, line 10 alone) and nothing is served.
            embassy_stm32::pac::EXTI.pr(0).write(|w| w.set_line(crate::fpga::DRDY, true));
        }
    }
}

/// One EXTI15_10 entry's DRDY work with the permit lent to it (DrdyHandler): DL1's admit, the
/// shed path or up to DRDY_SERVES_PER_ENTRY serves, and the service's time.
///
/// # Safety
/// Called only from DrdyHandler, which does not nest with itself (serve_drdy's terms).
#[inline(always)]
unsafe fn drdy_entry(permit: &g7250_safety::fpga_gate::BusPermit) {
    let bus = crate::fpga::Bus::attach(permit);
    let n = PER_DRDY.load(Ordering::Relaxed) as usize;
    // DL1 (spec ba97dbad, A3.10), two counts, each timed on TIM6's counter in 1 ms slices of
    // the backstop's counter (not embassy's clock, which a DRDY storm holds off). The
    // service's: at most DRDY_BUDGET_US from the admit to the end of the serves, a new slice from 0,
    // as 0149 (a1) counts it and as on 987f7d80; 192 kS/s sheds its share by it. The whole
    // vector's: at most DRDY_VECTOR_CAP_US, every entry's from ExtiEnter's TIM6 time to
    // ExtiLeave's ([`dl1_leave`]), shed ones included, carried over slices less the cap for
    // each (fpga_gate::drdy_carry), so only a storm reaches it (emu's T-B6-09 on 987f7d80:
    // every cycle inside the vector at 48 kHz with the service never shed; entries of about
    // 900 us back to back) and thread mode keeps about a quarter of any few ms, whatever one
    // entry costs; a second block is read only within the cap (fpga_gate::drdy_serve_again).
    // (emu's T-B10-56 and -57 on e7793681: the vector's time against the 500 us, 25.2 % lost
    // at 192 kS/s against 13.6 % on 987f7d80.) Past either the edge is shed: line 10's
    // pending bit cleared without a serve, counted (drdy_shed_ps); the stream's grid (WATCH)
    // counts the missed block as a loss of B11.7 at the next edge served (byte 30 bit [0]).
    // In the slice kept, the admit returns the kept times as they are (fpga_gate::drdy_admit,
    // host-tested), so they are stored only when the slice changed: the same values kept, fewer
    // stores an entry.
    let kept = DL1_SLICE.load(Ordering::Relaxed);
    let (serve_ok, slice, svc, busy) = g7250_safety::fpga_gate::drdy_admit(crate::backstop::counter(), kept, DL1_SVC_US.load(Ordering::Relaxed), DL1_BUSY_US.load(Ordering::Relaxed));
    if slice != kept {
        DL1_SLICE.store(slice, Ordering::Relaxed);
        DL1_SVC_US.store(svc, Ordering::Relaxed);
        DL1_BUSY_US.store(busy, Ordering::Relaxed);
    }
    if !serve_ok {
        if bus.drdy_pending() {
            bus.drdy_clear_pending();
            crate::wakes::drdy_shed();
            // The shed block counted lost now (rx_lost, byte 30 bit [0]), once: the watch's grid
            // moves on with it, so the next service does not count it again (ddc::DrdyWatch::shed).
            let blocks = WATCH.shed();
            if blocks != 0 {
                // SAFETY: the DRDY handler is the ring's only producer and does not nest with
                // itself; push_lost touches the producer's side only (the head's gap queue).
                unsafe { RING.push_lost(blocks.saturating_mul(n as u32)) };
            }
        }
        return;
    }
    // The service's time from here, after the admit (its span as on 987f7d80's, which had
    // the admit inside and no second-block test).
    let t0 = crate::backstop::tim6_us();
    for k in 0..g7250_safety::fpga_gate::DRDY_SERVES_PER_ENTRY {
        let (serve, clear) = g7250_safety::fpga_gate::drdy_first(bus.drdy_pending(), n != 0);
        // DL1: a second block only while the entry's time and the vector's stay under the
        // cap; else the edge stays pending and the next entry's admit judges it. Judged only
        // when a second edge is there to serve: with none, no block is read either way, so the
        // TIM6 read and the test are skipped (most entries at 48 a ms; the cap judged exactly
        // as before wherever a second block can be read).
        if k != 0 && serve && !g7250_safety::fpga_gate::drdy_serve_again(busy, dl1_entry_us()) {
            break;
        }
        if clear {
            bus.drdy_clear_pending();
        }
        if !serve {
            break;
        }
        // SAFETY: the DRDY service's only caller is EXTI15_10, which does not nest with itself.
        unsafe { serve_drdy(&bus, n) };
        // drdy_serves_ps on the load line (keyed 48's M3).
        crate::wakes::drdy_served();
    }
    DL1_SVC_US.store(svc.wrapping_add(g7250_safety::fpga_gate::drdy_spent_us(t0, crate::backstop::tim6_us())), Ordering::Relaxed);
}

/// DL1: the slice the times are kept for (the backstop's counter), the service's time and the
/// vector's, us. Written only by EXTI15_10's handlers, which do not nest with themselves.
static DL1_SLICE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static DL1_SVC_US: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static DL1_BUSY_US: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Set once a vector's span read 0 cycles (fpga_gate::drdy_cycles_us: the cycle counter off or
/// stopped, the bucket full); latched until a reset, raised as INTERNAL_ERROR ([`dl1_report`]).
/// Every span judged starts and ends inside one EXTI15_10 entry (ExtiEnter's read to ExtiLeave's,
/// and ExtiEnter's to the second service's read in dl1_entry_us), with no WFI or WFE between: on
/// the M7 CYCCNT may stop in sleep while the core clock is gated, but the only sleep is the
/// thread-mode executor's WFE, which cannot run until the handler returns, so a radio idling
/// between interrupts cannot latch this (board/check-no-sleep-in-handler.py on every image;
/// forbidden.rs; gate's add (2) after emu's time fault).
static DL1_CLOCK_STOPPED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The core cycles a microsecond, from the clock tree the firmware sets (console::CORE_HZ:
/// SYSCLK the HSI, 64 MHz, undivided, no PLL, no HSE and so no clock security fallback;
/// forbidden.rs checks it against main.rs clock_config). The vector's time is DWT cycles over it.
const DL1_CYCLES_PER_US: u32 = g7250_board::console::CORE_HZ / 1_000_000;
const _: () = assert!(DL1_CYCLES_PER_US * 1_000_000 == g7250_board::console::CORE_HZ && DL1_CYCLES_PER_US != 0);

/// DL1: `cycles` of the DWT cycle counter as the vector's us (fpga_gate::drdy_cycles_us), the
/// counter's stop flagged once.
#[inline(always)]
fn dl1_cycles_us(cycles: u32) -> u32 {
    if cycles == 0 {
        DL1_CLOCK_STOPPED.store(true, Ordering::Relaxed);
    }
    g7250_safety::fpga_gate::drdy_cycles_us(cycles, DL1_CYCLES_PER_US)
}

/// DL1: the entry's time so far, us: the DWT cycles since ExtiEnter's read (wakes.rs, the
/// vector's first handler), read wrapping. No TIM6 read: the slices alone are on TIM6's 1 ms (the
/// backstop's counter), and an entry's span is wholly on the cycle counter.
#[inline(always)]
fn dl1_entry_us() -> u32 {
    dl1_cycles_us(g7250_board::flash::cycles_now().wrapping_sub(crate::wakes::exti_enter_cycles()))
}

/// Once a second (main.rs, after the roll): once a vector's span read 0 cycles (DL1's time base
/// stopped; spec 9686ae02, A3.10, T-A3-83), INTERNAL_ERROR dl1-cycle-counter is raised, once a
/// power-on (fault::raise, latched: class 2, unkeyed and disarmed, TX blocked until a reset,
/// logged, one console line, fault_19), and the vector's bucket is held full until a reset, so
/// every DRDY edge is shed and counted lost (rx_lost) whatever the counter does after: DDC0
/// stops until the reset, the rest of receive and management go on. A debug probe writing DEMCR
/// or DWT_CTRL stops DDC0 so by design, and so does any code stopping CYCCNT (forbidden.rs: none
/// writes it but flash::cycle_counter_on). Out of line: the flash budget.
#[inline(never)]
pub fn dl1_report() {
    if DL1_CLOCK_STOPPED.load(Ordering::Relaxed) {
        // Atomic stores: the vector's own updates of the bucket at most a second's drain lower.
        DL1_BUSY_US.store(u32::MAX, Ordering::Relaxed);
        crate::fault::raise_internal(g7250_safety::fault::internal::DL1_CYCLE_COUNTER);
    }
}

/// DL1: EXTI15_10's leave (wakes.rs ExtiLeave, the vector's last handler): the entry's time, the
/// DWT `cycles` ExtiLeave read from ExtiEnter's, added to the vector's (fpga_gate::drdy_leave),
/// whether it served, shed or took line 13 alone; the service's 0 if the entry ended in a new
/// slice. The slice is the backstop's counter at the leave, as before.
#[inline(always)]
pub fn dl1_leave(cycles: u32) {
    // In the slice kept, only the vector's time changes (fpga_gate::drdy_leave, host-tested).
    let kept = DL1_SLICE.load(Ordering::Relaxed);
    let (slice, svc, busy) = g7250_safety::fpga_gate::drdy_leave(crate::backstop::counter(), kept, DL1_SVC_US.load(Ordering::Relaxed), DL1_BUSY_US.load(Ordering::Relaxed), dl1_cycles_us(cycles));
    if slice != kept {
        DL1_SLICE.store(slice, Ordering::Relaxed);
        DL1_SVC_US.store(svc, Ordering::Relaxed);
    }
    DL1_BUSY_US.store(busy, Ordering::Relaxed);
}

/// One DRDY service: `n` samples read and pushed, or the loss counted.
///
/// # Safety
/// Called only from EXTI15_10 (DrdyHandler), which does not nest with itself:
/// the ring's only producer and READ's only user.
unsafe fn serve_drdy(bus: &crate::fpga::Bus, n: usize) {
    {
        // Late against the DRDY edges (ddc::DrdyWatch's grid): after the next edge was due, the
        // missed blocks and this one are a loss of their own count (HIS 80, F4-Q6: what a late
        // read returns is not known; B11.7).
        // The clock inlined here, not crate::now: the DRDY service stays free of calls out of it.
        let late = WATCH.on_drdy(embassy_time::Instant::now().as_micros() as u32);
        // SAFETY: READ is this handler's alone, and the handler does not nest with itself; a
        // static buffer is not cleared at every DRDY (fw-m4's cost trim: a 48-byte memclr).
        // Its bytes are only used after `bus.read` fills them.
        let read_buf: &mut [u8; MAX_PER_DRDY * SAMPLE_BYTES] = unsafe { &mut *core::ptr::addr_of_mut!(READ) };
        let b = &mut read_buf[..n * SAMPLE_BYTES];
        let read = bus.command(g7250_safety::fpga_gate::Command::RxIq).is_ok();
        // SAFETY: this handler is the ring's only producer and does not nest with itself.
        unsafe {
            match late {
                // A block taken goes from the bus straight into the ring, no copy (Ring::push_with;
                // emu's DRDY diagnostic on 3e99a61f). On a full ring it is still read, into the
                // scratch buffer, so the bus cycle is the same; the drop is counted by push_with.
                Service::Take if read => {
                    // The second piece only when the block wraps the ring's end (0149 (a1),
                    // lever (iii): an empty read's set-up, about 25 instructions a DRDY).
                    if !RING.push_with(b.len(), |x, y| {
                        bus.read(x);
                        if !y.is_empty() {
                            bus.read(y);
                        }
                    }) {
                        bus.read(b);
                    }
                }
                // A block not read is lost too, where it fell.
                Service::Take => RING.push_lost(n as u32),
                // Late or skipped: read and not kept, as before.
                Service::Lost(blocks) => {
                    if read {
                        bus.read(b);
                    }
                    RING.push_lost(blocks.saturating_mul(n as u32));
                }
                Service::Skip => {
                    if read {
                        bus.read(b);
                    }
                }
            }
        }
    }
}

/// The 0x01 frame's one builder (g7250_safety::rx_frame::ConfigFrame; fw-m2's integration check,
/// I2): every 0x01 frame the board writes is its frame, so the receive tuning and a key
/// sequence's transmit bits (none today: the HIS gives no bits) never overwrite each other.
/// Thread mode only: the net task writes every frame.
pub static CONFIG: embassy_sync::blocking_mutex::Mutex<embassy_sync::blocking_mutex::raw::ThreadModeRawMutex, core::cell::Cell<g7250_safety::rx_frame::ConfigFrame>> =
    embassy_sync::blocking_mutex::Mutex::new(core::cell::Cell::new(g7250_safety::rx_frame::ConfigFrame::new()));

/// The one 0x01 write on the bus: command 0x01, then the frame (the builder's: [`CONFIG`]).
fn write_config(permit: &g7250_safety::fpga_gate::BusPermit, f: &[u8; 24]) -> bool {
    // 0146 (B6.1, A3.5): byte 0 bit 2, the FPGA's TX enable ([HIS] HIS 80), checked again before
    // each write: a frame with it set is not written, and the firmware enters the fault state.
    if !g7250_safety::rx_frame::frame_writable(f) {
        crate::fault::raise_internal(g7250_safety::fault::internal::FRAME_TX_BIT);
        return false;
    }
    let bus = crate::fpga::Bus::open(permit);
    if bus.command(g7250_safety::fpga_gate::Command::Config).is_err() {
        return false;
    }
    bus.write(f);
    true
}

/// A key step's 0x01 write (fw-m2's I2): the transmit bits on (`KeyStep::FpgaTxEnable`) or off
/// (`UnkeyStep::RfOff`), through the one builder, with the DDC0 reader stopped first and left
/// off for the DDC0 pass (g7250_safety::keyseq::write_key_frame, host-tested; K1). False at once without the bus permit
/// (none in this build: the FPGA bus gate is closed) or when the builder refuses (the HIS gives
/// no transmit bits). Called by the unkey's RF off (F3) and, once written, the key step
/// `FpgaTxEnable` (S2 item 4).
// Not called in the emulator keying build, whose FPGA steps are no-ops (main.rs fpga_step).
#[cfg_attr(feature = "emu-keys", allow(dead_code))]
pub fn key_frame(tx_on: bool) -> bool {
    let Some(permit) = g7250_safety::fpga_gate::permit() else { return false };
    // A key's frame: the builder takes the change only once its frame is on the bus (fw-m2's K2).
    // RF off: the builder keeps "RF off owed" even when the write fails, so no later frame (a
    // DDC0 retune or rate frame) carries the transmit bits again; it still holds that the FPGA may
    // have them until a frame with them off is on the bus (off_written; fw-m2's F1 on a7fec969).
    CONFIG.lock(|c| {
        let mut b = c.get();
        let frame = if tx_on {
            g7250_safety::keyseq::FACTS.fpga_tx_enable.and_then(|en| b.tx_enable(&permit, en).ok())
        } else {
            b.tx_disable(&permit)
        };
        let ok = g7250_safety::keyseq::write_key_frame(&mut KeyBus { permit: &permit }, frame);
        if ok {
            b.off_written();
        }
        if ok || !tx_on {
            c.set(b);
        }
        ok
    })
}

/// The bus and the reader for a key step's 0x01 write. The reader is stopped and left off: the
/// DDC0 pass (p2.rs ddc0_pass, ddc::Ddc0::pass) restarts it at its next pass and counts the gap as
/// a planned discard, at least one number skipped, no byte 30 bit 0 (spec 7421728; fw-m2's K1).
// Not called in the emulator keying build, whose FPGA steps are no-ops (main.rs fpga_step).
#[cfg_attr(feature = "emu-keys", allow(dead_code))]
struct KeyBus<'a> {
    permit: &'a g7250_safety::fpga_gate::BusPermit,
}

impl g7250_safety::keyseq::FrameBus for KeyBus<'_> {
    fn reader_on(&self) -> bool {
        on()
    }
    fn reader_stop(&mut self) {
        stop(&crate::fpga::Bus::attach(self.permit));
    }
    fn write(&mut self, frame: &[u8; 24]) -> bool {
        write_config(self.permit, frame)
    }
}

/// The board side of the DDC0 path (g7250_radio::ddc::RxBoard), with the bus permit and P-RX-2.
pub struct Board<'a> {
    pub permit: &'a g7250_safety::fpga_gate::BusPermit,
    pub cal: &'a g7250_safety::rx_frame::RxCal,
}

impl g7250_radio::ddc::RxBoard for Board<'_> {
    fn write_frame(&mut self, w: g7250_radio::ddc::Setup) -> bool {
        // The builder takes the new frame only once it is on the bus (fw-m2's K2). While RF off is
        // owed this frame carries the transmit bits off: on the bus, it is the RF off
        // (off_written; fw-m2's F1 on a7fec969).
        CONFIG.lock(|c| {
            let mut b = c.get();
            let Some(f) = b.receive(self.permit, self.cal, w.ksps, w.word) else { return false };
            let ok = write_config(self.permit, &f);
            if ok {
                b.off_written();
                c.set(b);
            }
            ok
        })
    }

    fn reader_start(&mut self, per_drdy: usize) {
        start(&crate::fpga::Bus::attach(self.permit), per_drdy);
    }

    fn reader_stop(&mut self) {
        stop(&crate::fpga::Bus::attach(self.permit));
    }

    fn reader_on(&self) -> bool {
        on()
    }
}
