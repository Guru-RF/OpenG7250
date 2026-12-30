// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Application of the G7250 main firmware, started by the boot stage from slot A or B.
//!
//! Milestone F1: safe state first, clocks on HSI, console banner, watchdog.
//! Milestone F2: CH394 on SPI6, IP configuration, discovery (`net`).
#![no_std]
#![no_main]

mod backstop;
mod cw_timer;
mod fault;
mod wakes;
mod fpga;
mod net;
mod p2;
mod mgmt_init;
mod nv;
mod once;
mod pa_dac;
// 0142 Annex P addendum: emu-keys and emu-ddc0 in one image only as the emulator keying and DDC0
// build, whose feature also sets record ddc0_keyed_max to its value under test.
#[cfg(all(feature = "emu-keys", feature = "emu-ddc0", not(feature = "emu-keys-ddc0")))]
compile_error!("emu-keys with emu-ddc0 only as the emulator keying and DDC0 build (feature emu-keys-ddc0; 0142 Annex P)");
#[cfg(all(feature = "emu-keys-prf3-mode0", feature = "emu-ddc0"))]
compile_error!("the threshold-mode keying build is never built with emu-ddc0 (0150 (a); Annex P)");
#[cfg(feature = "emu-keys")]
mod emu_keys;
mod spi1;
mod rx;
mod telemetry;
mod update;
#[cfg(feature = "measurement")]
mod measurement;
#[cfg(feature = "measurement")]
mod rf_path;

use embassy_executor::Spawner;
use embassy_stm32::wdg::IndependentWatchdog;
use embassy_stm32::interrupt;
use g7250_radio::mgmt::Reason;
use embassy_time::{Duration, Instant, Ticker, Timer};
use g7250_board::{FW_BETA, FW_BUILD, FW_MAJOR, FW_MINOR, FW_VERSION, console, early_init, println, safe, wdg};
use g7250_layout::header::{self, Header, Kind};
use g7250_layout::{Range, Slot};
use g7250_safety::keypath::Keyer;
use g7250_safety::tx::{KeyPermit, MEASURED, RfActuator, TxCore};

/// The radio side of a key and an unkey, through the A3.9a sequences of `g7250_safety::keyseq`
/// with `safe::KeySequence` (M4 S2-2). Unkey: each step's pins back, then the safe state ([HIS]
/// HIS 85). Key: `run_key` refuses while a pin fact is missing (`keyseq::FACTS`), and no key step
/// is written, so a permit keys nothing and `TX_STATE` bit 0 stays 0. No `KeyPermit` can exist in this build (`g7250_safety::tx`); the
/// assertion below stops a build with a complete calibration set until the sequence is in.
pub struct BoardRf;

#[cfg(not(feature = "emu-keys"))]
const _: () = assert!(
    !MEASURED.complete_for_tx(),
    "calibrated build: first write the A3.9a key sequence in BoardRf::key (safe::pins_out() before its first pin) and the unkey sequence in BoardRf::unkey (safe::pins_back() after its last), drive DAC channel 1 from KeyPath::drive_in_force() every pass (0085, 0086), and make g7250_safety::safe_state::KEY_SEQUENCE_PINS list exactly the safety pins outside the TX path check that the written key and unkey sequences move, no more and no fewer (the watchdog task's hold check leaves those out under safe::tx_check_paused()); g7250_safety::keyseq checks this at compile time against its step table (key_moves, unkey_moves, send_moves), so write the pins through that table; and keep the unkey's RF off (UnkeyStep::RfOff: rx::key_frame(false), after the drive to 0) and RF gone (UnkeyStep::RfGone: keyseq::UnkeyRun with the relays' timing, judged at each pass by Keyer::unkey_poll, before SEND, the T/R lines and the bias move back) in the written sequences (fw-m2's F3)"
);

// The same lock for the run-time path (0115 (a); M4 step 1): record `tx` bit 4, and with it a
// calibration from the stored set, needs the build to hold its part of the freeze rule (the board
// values, P-TX-1, P-SYS-9; A1.12 item 3, 0094 (b)). While it holds none, no stored set can
// calibrate this build. A build that holds them must have the key sequence first, as above.
#[cfg(not(feature = "emu-keys"))]
const _: () = assert!(
    !g7250_safety::freeze::build_holds_its_part(),
    "the build holds its part of the freeze rule (g7250_safety::freeze::BUILD_HOLDS): a stored set can now calibrate it, so first write the A3.9a key sequence in BoardRf::key and BoardRf::unkey, as the assertion above says, and remove both assertions only under review (M4 step 2)"
);

// The emulator keying build (0129 (a); coordinator, 10 Dec): it holds simulated board values and
// pin facts, so the two locks above do not apply to it (they stay as they are in every release
// and measurement build, crates/layout/tests/forbidden.rs). In their place: the key path must
// check the emulator's identity before the key sequence (0129 item 2), and the build must hold
// the simulated part of the freeze rule and complete pin facts, as nothing else would key.
#[cfg(feature = "emu-keys")]
const _: () = assert!(
    EMU_KEYS_KEY_PATH_CHECKS_IDENTITY && g7250_safety::freeze::build_holds_its_part() && g7250_safety::keyseq::IN_FORCE.complete(),
    "the emulator keying build keys only with the emulator's identity checked in BoardRf::key (0129 (a) item 2)"
);
// fw-m2's review of 70b03154, N2: TrAndRxAttenuator writes no chain B frame (the RX attenuator
// during TX, byte 59). The HIS's fact for it must not land without that write.
const _: () = assert!(
    g7250_safety::keyseq::FACTS.rx_attenuator_tx.is_none(),
    "RX_ATTENUATOR_TX_NEEDS_A_WRITE: keyseq::FACTS.rx_attenuator_tx is set: first write chain B's TX frame in BoardSequence's TrAndRxAttenuator step"
);
/// Set by hand next to the check in BoardRf::key: forbidden.rs checks that the check is there.
#[cfg(feature = "emu-keys")]
const EMU_KEYS_KEY_PATH_CHECKS_IDENTITY: bool = true;

/// P-RF-2 and P-RF-3 as the key path's relays hold them, given just before each key
/// (Keyer::key_timing; M4 S2-4): run_key judges B10.5's key latency with it.
static KEY_TIMING: cortex_m::interrupt::Mutex<core::cell::Cell<Option<g7250_safety::relays::Timing>>> = cortex_m::interrupt::Mutex::new(core::cell::Cell::new(None));

/// Each `tx_band` entry's SPI1 chain A TX low-pass bit (P-RF-1; [HIS] HIS 85): a release holds none
/// (P-RF-1 not measured), so no relay frame is ever written and no key passes ChainALatch; a
/// measurement build holds check 0.7's confirmed bits (0123).
#[cfg(not(any(feature = "measurement", feature = "emu-keys")))]
const CHAIN_A_BITS: [Option<u8>; g7250_radio::record::TX_BANDS.len()] = [None; g7250_radio::record::TX_BANDS.len()];
#[cfg(feature = "measurement")]
const CHAIN_A_BITS: [Option<u8>; g7250_radio::record::TX_BANDS.len()] = g7250_radio::provisional_rf::CHAIN_A_BIT;
/// The emulator keying build (0129 (a)): SIMULATED P-RF-1: band i's TX low-pass bit min(i, 6). Chain
/// A has seven filter bits for ten tx_band entries, so bands 6 to 9 share bit 6: a relay change
/// between two of them latches the same frame and shows nothing on chain A in this build (fw-m2's
/// review of 84f3e0ba, D3; the reference model gives each entry its own state). Never a fact of
/// the radio.
#[cfg(feature = "emu-keys")]
const CHAIN_A_BITS: [Option<u8>; g7250_radio::record::TX_BANDS.len()] = {
    let mut b = [None; g7250_radio::record::TX_BANDS.len()];
    let mut i = 0;
    while i < b.len() {
        b[i] = Some(if i < 6 { i as u8 } else { 6 });
        i += 1;
    }
    b
};

/// Whether chain A holds the frame of the relays' TX state (g7250_safety::keyseq::ChainALatch,
/// host-tested; M4 S2-5).
static CHAIN_A: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::keyseq::ChainALatch>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::keyseq::ChainALatch::new()));

/// When DAC channel 1 is written (g7250_safety::keyseq::DriveWriter, host-tested; M4 S2-3).
static DRIVE: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::keyseq::DriveWriter>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::keyseq::DriveWriter::new()));

fn drive_writer<R>(f: impl FnOnce(&mut g7250_safety::keyseq::DriveWriter) -> R) -> R {
    cortex_m::interrupt::free(|cs| {
        let c = DRIVE.borrow(cs);
        let mut w = c.get();
        let r = f(&mut w);
        c.set(w);
        r
    })
}

/// Whether a transfer may not run here: interrupts masked (PRIMASK set, or BASEPRI above 0), or not
/// in thread mode (an exception or interrupt handler, where the thread-mode lock of spi1.rs and
/// pa_dac.rs would panic). spi1.rs and pa_dac.rs refuse a transfer then, so none runs inside a
/// critical section and holds off the DRDY interrupt for its length (fw-m2's integration check,
/// I1; B11.7), and none is tried from a handler (fw-m2's review of 4a88615, N1).
pub(crate) fn interrupts_masked() -> bool {
    cortex_m::register::primask::read().is_inactive()
        || cortex_m::register::basepri::read() != 0
        || cortex_m::peripheral::SCB::vect_active() != cortex_m::peripheral::scb::VectActive::ThreadMode
}

/// Whether SPI1, SPI2 and SPI3's kernel clock mux reads as clock_config set it: SPI123SEL per_ck
/// (RCC_D2CCIP1R) and PERSEL the HSI (RCC_D1CCIPR). The embassy driver's bring-up reads both
/// back (`SealedRccPeripheral::frequency`) and panics on any clock that is not running: on emu's
/// trial of 23df38ce, the first SPI1 transfer (chain A's relay frame at the first PTT edge)
/// stopped the image with `restart: stop panic` and FAULT code 17 there. So spi1.rs and
/// pa_dac.rs check this first, and refuse their first transfer otherwise (fail closed: chain A
/// not latched, so no key; a DAC write not made), logged by the net task with the values read
/// at the first refusal of a start only (`take_spi_clock_refused`; fw-m2's L1 on a0558f5b: not
/// one line per refused attempt), never a panic in the key path.
pub(crate) fn spi123_clock_ok() -> bool {
    use embassy_stm32::pac;
    let (sel, per) = (pac::RCC.d2ccip1r().read().spi123sel(), pac::RCC.d1ccipr().read().persel());
    let ok = sel == pac::rcc::vals::Saisel::PER && per == pac::rcc::vals::Persel::HSI;
    if !ok && !SPI_CLOCK_TOLD.swap(true, core::sync::atomic::Ordering::Relaxed) {
        SPI_CLOCK_REFUSED.store(1 << 8 | (sel.to_bits() as u16) << 4 | per.to_bits() as u16, core::sync::atomic::Ordering::Relaxed);
    }
    ok
}

/// The first refusal of this start was recorded for the log: later ones are not.
static SPI_CLOCK_TOLD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// An SPI bring-up refused by [`spi123_clock_ok`] and not yet logged: bit 8 set, SPI123SEL in
/// bits 4-6, PERSEL in bits 0-1.
static SPI_CLOCK_REFUSED: core::sync::atomic::AtomicU16 = core::sync::atomic::AtomicU16::new(0);

/// SPI123SEL and PERSEL as read at a refused SPI bring-up since the last call (net.rs logs it).
pub fn take_spi_clock_refused() -> Option<(u8, u8)> {
    let v = SPI_CLOCK_REFUSED.swap(0, core::sync::atomic::Ordering::Relaxed);
    (v & 1 << 8 != 0).then_some(((v >> 4 & 7) as u8, (v & 3) as u8))
}

/// The pin configuration of an SPI bring-up (spi1.rs, pa_dac.rs), in one short critical section:
/// the GPIO configuration registers are read-modify-written, and the TX path check's reassert
/// (CEC executor) writes the same registers; between a read and its write it would be undone
/// (fw-m2's review of 4a88615, R1). Only the configuration: never a transfer
/// (crates/layout/tests/forbidden.rs).
pub(crate) fn pin_config<R>(f: impl FnOnce() -> R) -> R {
    cortex_m::interrupt::free(|_| f())
}

/// The unkey sequence carried over passes (keyseq::UnkeyRun, host-tested; fw-m2's F3).
static UNKEY: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::keyseq::UnkeyRun>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::keyseq::UnkeyRun::new()));

/// `f` on the unkey run. The run's steps (SPI2, the FPGA bus) go outside any critical section
/// (fw-m2's I1): the state is taken out, used, and put back; every caller is in the net task.
fn unkey_run<R>(f: impl FnOnce(&mut g7250_safety::keyseq::UnkeyRun) -> R) -> R {
    let mut u = cortex_m::interrupt::free(|cs| UNKEY.borrow(cs).get());
    let r = f(&mut u);
    cortex_m::interrupt::free(|cs| UNKEY.borrow(cs).set(u));
    r
}

/// RF is gone for a commanded reset (A1.9 step 2; `g7250_radio::mgmt::rf_gone_for_reset`): no
/// unkey run waits for RF gone, no RF off is still owed from an ended run (the FPGA would still
/// hold its transmit bits), no key sequence is under way and nothing is keyed (`keyed`: the key
/// path's source or the TX core's transmission; fw-m2's B1 on 18f98451). Not keyed since the
/// start: gone at once.
pub fn rf_gone_for_reset(keyed: bool) -> bool {
    let (pending, owed) = unkey_run(|u| (u.pending(), u.rf_off_owed()));
    let key_run = cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).get().pending());
    g7250_radio::mgmt::rf_gone_for_reset(pending, owed, key_run, keyed)
}

/// A drive write that failed while keying (at the RF step or while keyed): an internal error, so
/// the fault entry unkeys, drops the arm (reason 6 FAULT, unkey reason 5), releases SEND and
/// TUNER and refuses arm requests until a reset (spec 5fdd109; A3.5; fw-m2's review of the TX
/// path, F2), not a bare safe::reassert outside the unkey sequence. The failed code does not count
/// as written (keyseq::DriveWriter::failed). The log names the check "pa_dac". The fault acts at
/// the next pass (p2.rs sync_faults), not inside this call: until then the key path is still keyed
/// (fw-m2's K4; key path test ..._at_the_next_pass_t_a3_79_k4).
fn drive_failed() {
    drive_writer(|w| w.failed());
    fault::raise_internal(g7250_safety::fault::internal::PA_DAC);
}

/// A bias 0 write that failed (fw-m2's review of 11229ad9, A2): logged by the net task. PB14 is
/// low at both callers, so the outputs read VrefL anyway; the next key writes the 0s again first.
static BIAS_ZERO_FAILED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn bias_zero_failed() {
    BIAS_ZERO_FAILED.store(true, core::sync::atomic::Ordering::Relaxed);
}

/// Whether a bias 0 write failed since the last call (net.rs logs it).
pub fn take_bias_zero_failed() -> bool {
    BIAS_ZERO_FAILED.swap(false, core::sync::atomic::Ordering::Relaxed)
}

/// When a pending unkey's RF counts as gone by time, µs (UNKEY; keyseq::UnkeyRun::gone_due_us):
/// the safety tick is due then too (session::safety_tick_due; T-A3-76).
pub fn unkey_gone_due_us() -> Option<u64> {
    cortex_m::interrupt::free(|cs| UNKEY.borrow(cs).get().gone_due_us())
}

/// When a key under way ends its settle, us (KEY_RUN), for the net task's wake (fw-m2's K2;
/// session::sleep_bound_us).
pub fn key_due_us() -> Option<u64> {
    cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).get().settle_end_us())
}

/// The key sequence under way, carried over passes (keyseq::KeyRun; fw's F2 on 70b03154).
static KEY_RUN: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::keyseq::KeyRun>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::keyseq::KeyRun::new()));

/// The transmit bias of the key in progress (KeyPermit::bias, P-PWR-5), set by BoardRf::key before
/// the key sequence, written at its BiasAndChainA step (M4 S2-6). It keeps the last permit's codes
/// after the unkey (fw-m2's review of f6dee213, B-1): only a key's BiasAndChainA reads it, and
/// every key sets it first; the DAC itself is back at 0 (TrBiasChainABack).
static KEY_BIAS: cortex_m::interrupt::Mutex<core::cell::Cell<[u16; 3]>> = cortex_m::interrupt::Mutex::new(core::cell::Cell::new([0; 3]));

/// A key step reached its bias step (the bias channels and chain A's frame written): the unkey then
/// writes them back (BoardSequence::unkey_step). Never set in a release: its keys take no step.
static KEYED_BUSES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The key and unkey steps that go through the FPGA (behind the bus gate, which stays closed).
#[derive(Clone, Copy)]
enum FpgaStep {
    Send,
    SendReleased,
    RfDelay,
    TxEnable,
}

/// An FPGA step. The emulator keying build: a no-op, logged (0129 (a): the gate stays closed, no
/// DUC RF; SEND simulated on the FPGA, coordinator, 10 Dec). The emulator's FPGA models no RF delay
/// (DUC byte 13), so on the emulator the time from SEND to RF is 0 (fw-m2's review, N1). Every other build: only the transmit
/// enable has a path (rx::key_frame, refused while the gate is closed and HIS 80 gives no bits);
/// SEND on the FPGA and the RF delay have none, so they fail (no build without emu-keys reaches
/// them: its facts are incomplete).
fn fpga_step(s: FpgaStep) -> bool {
    #[cfg(feature = "emu-keys")]
    {
        emu_keys::note_noop(match s {
            FpgaStep::Send => emu_keys::Noop::Send,
            FpgaStep::SendReleased => emu_keys::Noop::SendReleased,
            FpgaStep::RfDelay => emu_keys::Noop::RfDelay,
            FpgaStep::TxEnable => emu_keys::Noop::TxEnable,
        });
        true
    }
    #[cfg(not(feature = "emu-keys"))]
    match s {
        FpgaStep::TxEnable => rx::key_frame(true),
        FpgaStep::Send | FpgaStep::SendReleased | FpgaStep::RfDelay => false,
    }
}

/// The board's key and unkey sequences: safe::KeySequence's pins, with DAC channel 1 (the drive)
/// written on SPI2 (pa_dac.rs) at the RF step, before RF, and set to 0 first at RF off, as
/// keyseq::DriveWriter says (M4 S2-3; HIS 85: the drive goes first). A drive write that fails
/// stops the key sequence at its RF step (run_key then unkeys) and raises INTERNAL_ERROR
/// (drive_failed; spec 5fdd109, T-A3-79).
struct BoardSequence;

impl g7250_safety::keyseq::SeqActuator for BoardSequence {
    /// The time after RF off's writes (the drive to 0, the FPGA's RF off), for RF gone's count.
    fn now_us(&mut self) -> Option<u64> {
        Some(crate::now().as_micros())
    }
    fn pins_out(&mut self) {
        safe::KeySequence.pins_out();
    }
    fn pins_back(&mut self) {
        safe::KeySequence.pins_back();
        #[cfg(feature = "emu-keys")]
        emu_keys::note_step(g7250_safety::emu_keys::Step::PinsBack);
    }
    /// The A3.9a key steps (M4 S2-6; coordinator, 10 Dec), reached only with complete pin facts
    /// (`keyseq::IN_FORCE`: the emulator keying build's simulated ones; a release's and a
    /// measurement build's are incomplete, so `run_key` takes no step there). False stops the
    /// sequence, and `run_key` unkeys.
    fn key_step(&mut self, s: g7250_safety::keyseq::KeyStep) -> bool {
        use g7250_safety::keyseq::{IN_FORCE, KeyStep};
        // The emulator keying build logs each step in the order taken (T-A3-80).
        #[cfg(feature = "emu-keys")]
        emu_keys::note_step(g7250_safety::emu_keys::Step::of_key(s));
        match s {
            KeyStep::BiasAndChainA => {
                // PB14 still low: the bias channels 0 first, so the shift register holds a 0 for
                // the first LD after RESET is released ([HIS] HIS 85 "RESET and the 0 words").
                if !pa_dac::write_bias_zero() {
                    return false;
                }
                KEYED_BUSES.store(true, core::sync::atomic::Ordering::Relaxed);
                // PB14 high, PA10 low (chain A's outputs: the relays latched the TX state's frame,
                // bit 7 clear, S2-5).
                safe::KeySequence.key_step(s);
                // The transmit bias (P-PWR-5, this key's permit) into channels 2, 7, 8, recorded in
                // DAC_BIAS_LAST first, so the record never shows less than may have been written;
                // the unkey writes the 0s and records them.
                let bias = cortex_m::interrupt::free(|cs| KEY_BIAS.borrow(cs).get());
                for (b, c) in safe::DAC_BIAS_LAST.iter().zip(bias) {
                    b.store(c, core::sync::atomic::Ordering::Relaxed);
                }
                if !pa_dac::write_bias(bias) {
                    return false;
                }
                // Chain A keeps the relays' TX frame, bit 7 clear (a key needs it latched): its T/R
                // bit moves with the T/R lines, at the next step.
                true
            }
            // The T/R elements together (coordinator, 10 Dec; A3.9a item 4): the T/R lines to their
            // TX levels, then chain A's frame with its T/R bit 7 set ([HIS] HIS 85, 27a96e7a: set
            // in transmit, PROBABLE), latched. The RX attenuator during TX (chain B, byte 59): its
            // bits are MEDIUM to HYPOTHESIS (HIS 85); no frame is written (the emulator keying
            // build's fact is simulated as "no change"; the HIS fact cannot land without its write,
            // the assertion RX_ATTENUATOR_TX_NEEDS_A_WRITE below).
            KeyStep::TrAndRxAttenuator => {
                safe::KeySequence.key_step(s);
                let Some(frame) = cortex_m::interrupt::free(|cs| CHAIN_A.borrow(cs).get().key_frame(IN_FORCE.chain_a_tx_bit)) else { return false };
                spi1::shift_then(frame, safe::chain_a_latch_pulse)
            }
            // t_settle from the last relay change, the bias settle inside it (keyseq::key_settle_us,
            // within B10.5's bound: run_key checked). A bounded wait in the net task; interrupts
            // stay enabled (DRDY, the TX path check).
            // The settle has passed by the time this step is taken: keyseq::KeyRun waits it over
            // passes, never in a spin (fw's F2), so the net task reads port 1027 meanwhile.
            KeyStep::Settle => true,
            KeyStep::Send => fpga_step(FpgaStep::Send),
            KeyStep::RfDelay => fpga_step(FpgaStep::RfDelay),
            KeyStep::Rf => {
                let code = drive_writer(|w| w.before_rf());
                if !pa_dac::write_drive(code) {
                    drive_failed();
                    return false;
                }
                fpga_step(FpgaStep::TxEnable)
            }
        }
    }
    fn unkey_step(&mut self, s: g7250_safety::keyseq::UnkeyStep) {
        use g7250_safety::keyseq::UnkeyStep;
        #[cfg(feature = "emu-keys")]
        if s == UnkeyStep::RfOff {
            emu_keys::note_rf_off();
        } else {
            emu_keys::note_step(g7250_safety::emu_keys::Step::of_unkey(s));
        }
        if s == UnkeyStep::RfOff
            && let Some(code) = drive_writer(|w| w.at_unkey())
        {
            // A failed write is covered by the safe state: PB14 goes low at the end of this
            // sequence (pins_back), and every output then reads VrefL.
            let _ = pa_dac::write_drive(code);
        }
        if s == UnkeyStep::SendReleased {
            let _ = fpga_step(FpgaStep::SendReleased);
        }
        safe::KeySequence.unkey_step(s);
        // Only after a key reached its bias step (never in a release, whose keys take no step):
        // the bias channels 0 behind PB14 low (HIS 85: 0 whenever not transmitting), and chain A's
        // frame with bit 7 clear behind PA10 high, so the next PA10 low shows no T/R bit.
        if s == UnkeyStep::TrBiasChainABack && KEYED_BUSES.swap(false, core::sync::atomic::Ordering::Relaxed) {
            if !pa_dac::write_bias_zero() {
                bias_zero_failed();
            }
            for b in &safe::DAC_BIAS_LAST {
                b.store(0, core::sync::atomic::Ordering::Relaxed);
            }
            let back = cortex_m::interrupt::free(|cs| CHAIN_A.borrow(cs).get().unkey_frame(g7250_safety::keyseq::IN_FORCE.chain_a_tx_bit));
            if let Some(frame) = back {
                let _ = spi1::shift_then(frame, safe::chain_a_latch_pulse);
            }
        }
    }
    /// A3.9a item 1c (0131; T-A3-80): at the first RF off that failed while RF was on, PB14 low
    /// first (HIS 85 S1's order), then the bias DAC channels 2, 7, 8 to 0, recorded in
    /// safe::DAC_BIAS_LAST, which the TX path check reads (F1). The bias goes first and the fault
    /// with INTERNAL_ERROR `rf-off` follows at the next pass, before SEND is released, as item 1c
    /// says (spec 44d715b). A failed bias write is logged (bias_zero_failed) and leaves PB14 low,
    /// so every output still reads VrefL whatever the DAC's latches hold: DAC_BIAS_LAST records 0,
    /// the outputs' level. A word that failed partway may leave a partial word in the shift
    /// register, which the first LD after RESET is released would latch: the next key writes the
    /// 0 words again before it releases RESET (BiasAndChainA).
    ///
    /// PB14 stays low here, by item 1c and Table A3-6b (its safe level in the fault state). [HIS]
    /// HIS 85 ("RESET and the 0 words, each alone", his/next a2409b1c): either step alone gives
    /// VrefL; its write order ends with PB14 high, because RESET does not clear the shift register
    /// (the first LD after RESET is released latches the word it holds); that last step is not
    /// taken on this path: RESET held low keeps every output at VrefL whatever a later LD latches,
    /// and the 0 words leave the shift register holding a 0 for whenever RESET is released later,
    /// by the safe state's lifting, not by this path (coordinator, 10 Dec).
    fn bias_safe(&mut self) {
        #[cfg(feature = "emu-keys")]
        emu_keys::note_step(g7250_safety::emu_keys::Step::BiasSafe);
        safe::KeySequence.bias_safe();
        if !pa_dac::write_bias_zero() {
            bias_zero_failed();
        }
        for b in &safe::DAC_BIAS_LAST {
            b.store(0, core::sync::atomic::Ordering::Relaxed);
        }
    }
    fn rf_off(&mut self) -> bool {
        // The drive to 0 first (HIS 85), then RF off at the FPGA: the transmit bits off through
        // the one 0x01 builder, the DDC0 reader paused around it (rx::key_frame; I2; F3), with
        // its result (K2). Refused in this build: no bus permit (the gate is closed); every unkey
        // here follows no RF step, so the result changes nothing.
        self.unkey_step(g7250_safety::keyseq::UnkeyStep::RfOff);
        // The emulator keying build: RF off is a no-op with the gate closed, its result the
        // emulator's RF-off word (T-A3-80's fixture; 0 took).
        #[cfg(feature = "emu-keys")]
        {
            emu_keys::note_rf_off_noop();
            let took = g7250_safety::emu_keys::rf_off_took(emu_keys::rf_off_word());
            emu_keys::note_rf_off_result(took);
            took
        }
        #[cfg(not(feature = "emu-keys"))]
        rx::key_frame(false)
    }
}

impl RfActuator for BoardRf {
    fn unkey(&mut self) {
        // The keyer timer stops and its element output goes off here, before RF off, under its
        // lock and after any write it made (gate's terms: unkey and faults win). In the emulator
        // keying build an element cut short by this unkey ends here (spec c8e72a5e; emu's point
        // 2). No element on: nothing.
        cw_timer::force_off();
        // The A3.9a unkey sequence (M4 S2-2): the drive to 0 first if it was written (S2-3) and RF
        // off now; the rest (SEND, the T/R lines, the bias, chain A, pins_back re-applying the
        // safe state and clearing PINS_OUT) once RF is gone, judged at each pass by unkey_poll
        // with the relays' timing (keyseq::UnkeyRun; fw-m2's F3). Without an RF step since the
        // last unkey (every unkey in this build) the whole sequence runs at once, as before.
        // A key sequence under way is given up first (fw's F2): RF never came on, so the unkey
        // below runs whole, at once.
        // A run given up before RF: its settle's end, so the T/R elements settle before going back
        // (keyseq::UnkeyRun::start; HIS-07, gate on T-B10-51).
        let tr_at = cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).replace(g7250_safety::keyseq::KeyRun::new())).settle_end_us();
        let rf_was_on = drive_writer(|w| w.rf_reached());
        let timing = cortex_m::interrupt::free(|cs| KEY_TIMING.borrow(cs).get());
        // RF off that did not reach the FPGA while RF was on: INTERNAL_ERROR, and the run tries it
        // again at each pass, moving nothing else until it succeeds (fw-m2's K2).
        if !unkey_run(|u| u.start(&mut BoardSequence, crate::now().as_micros(), timing.as_ref(), rf_was_on, tr_at)) {
            fault::raise_internal(g7250_safety::fault::internal::RF_OFF);
        }
    }
}

impl Keyer for BoardRf {
    fn key(&mut self, permit: &KeyPermit<'_>) -> bool {
        // The A3.9a key sequence (M4 S2-2): run_key calls safe::pins_out() before it moves the
        // first TX-side pin, and judges the key latency with the relays' timing the key path gave
        // just before (key_timing; None without relays: FactsPending). It keys with the facts in
        // force (keyseq::IN_FORCE): in a release and a measurement build the HIS's, incomplete
        // (FactsPending), so it moves none; only the emulator keying build's simulated ones are
        // complete (BoardSequence's key steps). Not keyed, the safe state is re-applied, as before.
        // A key needs chain A to hold the frame of the relays' TX state (M4 S2-5): else nothing.
        // No key while an unkey waits for RF to be gone (F3): and no reassert either, which would
        // move the T/R lines back while RF may still be present (HIS 85).
        // Nor while RF off is still owed from an ended run (fw-m2's N1 on K2a): the builder still
        // holds the transmit bits until RF off reaches the FPGA.
        if unkey_run(|u| u.pending() || u.rf_off_owed()) {
            return false;
        }
        // The emulator keying build (0129 (a) item 2): keys only with the emulator's identity
        // present, read here at every key, not only at boot (an SWD flash passes neither boot nor
        // update). Absent: nothing keys, the safe state is re-applied, and the log says why.
        // A run under way is given up, not reset: the unkey reads its settle's end (HIS-07), as
        // after the Err branch's abandon.
        #[cfg(feature = "emu-keys")]
        if !g7250_safety::emu_keys::may_key(emu_keys::identity_word()) {
            let was_pending = cortex_m::interrupt::free(|cs| {
                let mut r = KEY_RUN.borrow(cs).get();
                let p = r.pending();
                r.abandon();
                KEY_RUN.borrow(cs).set(r);
                p
            });
            if emu_keys::note_not_keyed() {
                println!("app: TEST {}", g7250_safety::emu_keys::NOT_KEYED);
            }
            // As the Err branch below (fw-m2's K1 on 1f205077): a run under way is left to the
            // key path's unkey (key_pending is now false, so it gives the key up at once), which
            // puts the pins back in order and the bias record at 0 before the check resumes; a
            // reassert here would end the TX path check's pause while DAC_BIAS_LAST still holds
            // the codes.
            if !was_pending {
                safe::reassert();
            }
            return false;
        }
        // The transmit bias of this key (P-PWR-5 of the calibration; 0112), for its bias step.
        cortex_m::interrupt::free(|cs| KEY_BIAS.borrow(cs).set(permit.bias()));
        let latched = cortex_m::interrupt::free(|cs| CHAIN_A.borrow(cs).get().may_key());
        let timing = cortex_m::interrupt::free(|cs| KEY_TIMING.borrow(cs).get());
        // The key sequence over passes (keyseq::KeyRun; fw's F2): started here, or gone on with
        // while its settle runs (the key path calls again at each pass with a new permit).
        let mut run = cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).get());
        let was_pending = run.pending();
        let out = if latched {
            run.start(&g7250_safety::keyseq::IN_FORCE, timing.as_ref(), &mut BoardSequence, crate::now().as_micros())
        } else {
            // Chain A no longer holds the TX frame: a run under way is given up (the key path then
            // unkeys); a new key takes nothing.
            run.abandon();
            Err(g7250_safety::keyseq::KeyStop::FactsPending)
        };
        cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).set(run));
        match out {
            Ok(g7250_safety::keyseq::KeyProgress::Keyed) => true,
            // Under way: pins out, the T/R elements in TX, no RF; nothing re-applied.
            Ok(g7250_safety::keyseq::KeyProgress::Pending) => false,
            // Not keyed: the safe state is re-applied, as before, unless a run was under way, whose
            // unkey (the key path's, at once: no RF step) puts every pin back in order.
            Err(_) => {
                if !was_pending {
                    safe::reassert();
                }
                false
            }
        }
    }
    fn key_pending(&self) -> bool {
        cortex_m::interrupt::free(|cs| KEY_RUN.borrow(cs).get().pending())
    }
    /// The CW waveform goes through the DUC on the FPGA bus, which stays closed (fpga_gate):
    /// nothing to write. The element output is the keyer timer's, at the actual edge
    /// (cw_timer.rs; the emulator keying build's element word, spec c8e72a5e): the key path's
    /// call here, from its mirror at a tick, writes nothing.
    fn cw_element(&mut self, _on: bool) {}
    /// The keyer is the keyer timer's (cw_timer.rs): the key path's inputs to it, and its keyer
    /// back as the key path's mirror. The key path's time is not used: the timer steps at its own.
    fn cw_sync(&mut self, cw: &mut g7250_safety::cw::CwKeyer, i: &g7250_safety::keypath::CwInputs<'_>) {
        cw_timer::sync(cw, i.active, i.dot, i.dash, i.duc, i.duc_generation);
    }
    /// The ATU latches stay unwritten until P-ATU-1 (HIS 85, HIS-08): a cycle could not tune,
    /// so it fails at once. Never called: no cycle can start in this build.
    fn atu_step(&mut self, _now_ms: u64) -> Option<bool> {
        Some(false)
    }
    /// The relays were commanded to `state` (M4 S2-5): a TX state's chain A frame (its TX
    /// low-pass bit, bit 7 clear) goes out on SPI1 with one rising edge of PA11, PA10 untouched;
    /// whether it was latched decides whether a key may follow (ChainALatch). Nothing for a
    /// receive state or a band whose bit is not known, which in a release is every band.
    fn relay_state(&mut self, state: g7250_safety::relays::PathState) {
        let frame = cortex_m::interrupt::free(|cs| {
            let c = CHAIN_A.borrow(cs);
            let mut l = c.get();
            let f = l.on_state(state, &CHAIN_A_BITS);
            c.set(l);
            f
        });
        if let Some(frame) = frame {
            // The emulator keying build (gate review 32, W1; fw-m2): its chain A bits are simulated,
            // so no frame goes out (no SPI1 transfer, no PA11 edge) until the emulator's identity
            // is seen, as for every other emu-keys pin move. on_state left chain A not latched, so
            // a key cannot follow, and the first relay change after the identity is seen writes it.
            // A frame held back here is not resent when the identity appears: keys stay refused
            // until the next relay change (fw-m2's review of 7809537c, W1-a).
            #[cfg(feature = "emu-keys")]
            if !g7250_safety::emu_keys::may_key(emu_keys::identity_word()) {
                return;
            }
            let ok = spi1::shift_then(frame, safe::chain_a_latch_pulse);
            cortex_m::interrupt::free(|cs| {
                let c = CHAIN_A.borrow(cs);
                let mut l = c.get();
                l.latched(ok);
                c.set(l);
            });
        }
    }
    fn unkey_poll(&mut self, now_ms: u64, fwd_mw: Option<u32>) {
        // Threshold mode, t_reset_wait after the unkey with a reading still at or above P_rf_off
        // (fw-m2's K3): RF_NOT_KEYED (A3.9a item 1a); the run waits on, so nothing moves back to
        // receive while RF is present (HIS 85). With no reading, RF counts as gone t_rf_off after
        // the unkey (spec 7421728); the missing reading is the plausibility check's fault. RF off
        // still owed past an ended run is tried again here at each pass (fw-m2's N1).
        // The time in µs, as the run's start (unkey): RF gone by the guard at t_rf_off, not at the
        // next whole ms past it (T-A3-76). `now_ms` is the key path's ms.
        let _ = now_ms;
        if let g7250_safety::keyseq::UnkeyPoll::AtBound { .. } = unkey_run(|u| u.poll(&mut BoardSequence, crate::now().as_micros(), fwd_mw)) {
            fault::raise(g7250_safety::fault::code::RF_NOT_KEYED);
        }
    }
    fn key_timing(&mut self, timing: Option<g7250_safety::relays::Timing>) {
        cortex_m::interrupt::free(|cs| KEY_TIMING.borrow(cs).set(timing));
    }
    /// The unkey sequence still waits for RF gone, SEND not yet released (keyseq::UnkeyRun): the
    /// relays command nothing until it ends (A3.9a items 1 and 4; T-A3-76).
    fn unkey_pending(&self) -> bool {
        unkey_run(|u| u.pending())
    }
    /// The key sequence settles after its T/R relay's command (keyseq KeyRun's settle step)
    /// wherever it takes steps at all: the facts in force complete (the emulator keying build).
    fn key_settles(&self) -> bool {
        g7250_safety::keyseq::IN_FORCE.complete()
    }
    /// The drive in force (M4 S2-3): written to DAC channel 1 only past a key sequence's RF step,
    /// at each change (keyseq::DriveWriter); before that, nothing (in a release and a measurement
    /// build always nothing: their keys take no step, IN_FORCE incomplete; the emulator keying
    /// build writes the drive in force, byte 345 capped by P-PWR-1 at L, at its RF step). A
    /// write that fails raises INTERNAL_ERROR, whose fault entry unkeys through the unkey
    /// sequence and drops the arm (drive_failed; spec 5fdd109, T-A3-79; F2).
    fn drive_level(&mut self, level: u8) {
        if let Some(code) = drive_writer(|w| w.set(level))
            && !pa_dac::write_drive(code)
        {
            drive_failed();
        }
    }
}

#[cfg(not(feature = "slot-b"))]
const SLOT: Slot = Slot::A;
#[cfg(feature = "slot-b")]
const SLOT: Slot = Slot::B;
const SLOT_RANGE: Range = SLOT.range();

#[unsafe(link_section = ".image_header")]
#[used]
static HEADER: [u8; header::HEADER_LEN] = header::to_bytes(
    &Header::unsealed(Kind::Application, SLOT_RANGE.start, FW_VERSION, FW_BETA, env!("G7250_REV")).with_marks(IMAGE_MARKS),
);

/// The header's marks: the emulator keying build (0129 (a) item 2) and the emulator DDC0 build
/// (0134 (a) item 3) mark their image a test image, set here at compile time so no sealing step can
/// leave it out; every other build: none.
const IMAGE_MARKS: u8 = if cfg!(any(feature = "emu-keys", feature = "emu-ddc0")) { header::MARK_TEST_IMAGE } else { 0 };

/// The watchdog is refreshed from its own task, so a stalled executor resets the MCU.
pub(crate) const WDG_PET_MS: u64 = 250;
const WDG_PET: Duration = Duration::from_millis(WDG_PET_MS);

#[embassy_executor::task]
async fn watchdog(mut wd: IndependentWatchdog<'static, embassy_stm32::peripherals::IWDG1>) {
    let mut t = Ticker::every(WDG_PET);
    loop {
        let t0 = crate::now();
        // Not transmitting: the safe state must hold. If it does not, put it back; the fault path
        // comes with the safety core (F3). The TX-side pins are the TX path check's (tx_path
        // task, A3.6b); the other safety pins here. While the TX path check is paused (keyed, or
        // the key or unkey sequence has pins out; safe::tx_check_paused; fw review N2), only the
        // pins the key sequence moves (PH10, the ATU strobes: safe_state::KEY_SEQUENCE_PINS) are
        // left out; every other safety pin is still checked and put back (fw review F5). A full
        // reassert there would move the key's pins and clear PINS_OUT.
        let paused = safe::tx_check_paused();
        if !safe::holds_for_watchdog(paused) {
            // A3.5: a TX path not blocked (drop event 13), class 2, latched until a reset; the
            // safe state is put back at once (HIS 85).
            if paused {
                safe::reassert_for_watchdog_paused();
            } else {
                safe::reassert();
            }
            fault::raise(g7250_safety::fault::code::TX_PATH_NOT_BLOCKED);
            println!("app: FAULT safe state found not held; re-applied");
        }
        wd.pet();
        g7250_board::flash::iwdg_refreshed_now();
        update::watchdog_petted(crate::now_ms());
        wakes::note(wakes::Task::Watchdog, crate::since(t0).as_micros());
        t.next().await;
    }
}

fn clock_config() -> embassy_stm32::Config {
    use embassy_stm32::rcc::*;
    let mut c = embassy_stm32::Config::default();
    // Every DMA vector the HAL's init enables (vendored dma_bdma.rs init: each BDMA channel, DMA1
    // and DMA2 stream and the MDMA, set to these and enabled) at the layout's 1, below the
    // backstop's timer (spec ba97dbad): SPI6's BDMA, and the unused DMA1, DMA2 and MDMA, whose
    // default P0 was irq_priorities_check's fault on emu's 6d5b7890 runs (interrupt 11,
    // DMA1_STREAM0).
    c.bdma_interrupt_priority = embassy_stm32::interrupt::Priority::P1;
    c.dma_interrupt_priority = embassy_stm32::interrupt::Priority::P1;
    c.mdma_interrupt_priority = embassy_stm32::interrupt::Priority::P1;
    // HSI 64 MHz, no HSE, no PLL: the HSE frequency is not in the HIS (question F1-Q2).
    c.rcc.hsi = Some(HSIPrescaler::DIV1);
    c.rcc.csi = false;
    // HSI48 is the RNG kernel clock (RNGSEL reset value, RM0468); the RNG makes the management
    // challenges (A1.10; [HIS] HIS 10).
    c.rcc.hsi48 = Some(Default::default());
    c.rcc.hse = None;
    c.rcc.pll1 = None;
    c.rcc.pll2 = None;
    c.rcc.pll3 = None;
    c.rcc.sys = Sysclk::HSI;
    c.rcc.d1c_pre = AHBPrescaler::DIV1;
    c.rcc.ahb_pre = AHBPrescaler::DIV1;
    c.rcc.apb1_pre = APBPrescaler::DIV1;
    c.rcc.apb2_pre = APBPrescaler::DIV1;
    c.rcc.apb3_pre = APBPrescaler::DIV1;
    c.rcc.apb4_pre = APBPrescaler::DIV1;
    c.rcc.voltage_scale = VoltageScale::Scale1;
    // [HIS] HIS 10 (`d199d33`, MEDIUM): the board is wired for "SMPS supplies the LDO, SMPS output
    // 2.5 V also available to external circuits" (RM0468), and firmware selects this
    // configuration and no other. PWR_CR3 is write-once per power-on: if the vendor bootloader
    // already wrote it, this write has no effect (the boot stage reports the value it found).
    c.rcc.supply_config = SupplyConfig::SMPSExternalLDO(SMPSSupplyVoltage::V2_5);
    // SPI1, SPI2 and SPI3 share one kernel clock: with no PLL it is per_ck, the HSI. SPI2 is the
    // PA DAC's (pa_dac.rs, M4 S2-3; in every build, used only from a key sequence's RF step), and a
    // measurement build drives SPI1 for RF_PATH_TEST (0125 (a); rf_path.rs). Only the clock mux:
    // no SPI is enabled here.
    c.rcc.mux.persel = mux::Persel::HSI;
    c.rcc.mux.spi123sel = mux::Saisel::PER;
    c
}

/// The EXTI vectors embassy's exti::init enables that the board does not use, as ICER0 bits:
/// masked at start (main). All six are below 32 on the H725 (EXTI0-EXTI4 6-10, EXTI9_5 23).
const UNUSED_EXTI: u32 = {
    let v = [
        embassy_stm32::interrupt::EXTI0 as u32,
        embassy_stm32::interrupt::EXTI1 as u32,
        embassy_stm32::interrupt::EXTI2 as u32,
        embassy_stm32::interrupt::EXTI3 as u32,
        embassy_stm32::interrupt::EXTI4 as u32,
        embassy_stm32::interrupt::EXTI9_5 as u32,
    ];
    let mut m = 0u32;
    let mut i = 0;
    while i < v.len() {
        assert!(v[i] < 32);
        m |= 1 << v[i];
        i += 1;
    }
    m
};

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    early_init();
    // The DDC0 ring's NOLOAD section, before any interrupt can reach the ring (rx.rs).
    rx::clear_dtcm();
    // The instruction cache: code runs from flash with wait states (RM0468). Safe here: the
    // application never writes the flash it runs from. The data cache stays off: flash read back
    // after a program or erase, and the store, would need cache maintenance.
    // SAFETY: the core peripherals are taken once, at the start, for this only.
    unsafe { cortex_m::Peripherals::steal() }.SCB.enable_icache();
    // What the boot stage hands over: the reset flags (read once per start, by it; 0068) and the
    // TX path check's state. Without a handover nothing kept in RAM is believed.
    let handover = g7250_board::persist::take_handover();
    let flags = handover.map_or(g7250_board::reset::Flags::default(), |h| h.reset);
    cortex_m::interrupt::free(|cs| HANDOVER.borrow(cs).set(handover));
    // The counters of A3.5 over resets without power loss (TRIP_COUNT, fault entries, resets):
    // before anything else reads or writes the persist block. Then this reset is counted.
    let (counters, kept) = g7250_board::persist::start(flags.power_lost());
    let trips = counters.trip_count;
    if let Some(rc) = flags.counted() {
        let mut c = counters;
        c.count_reset(rc);
        g7250_board::persist::set(&c);
    }

    // The boot stage set the core supply once; the HAL init must not write it (vendored patch
    // "supply-once") and runs only if it holds the board's configuration and is ready.
    let (supply_ok, cr3) = g7250_board::supply::ready_for_init();
    if !supply_ok {
        let o = if g7250_safety::supply::is_his10(cr3) {
            g7250_safety::supply::Outcome::NotReady { cr3 }
        } else {
            g7250_safety::supply::Outcome::Mismatch { found: cr3 }
        };
        hold_without_hal(o);
    }
    let p = embassy_stm32::init(clock_config());
    // The EXTI vectors the vendored HAL's init enables (embassy-stm32 src/exti/mod.rs: exti::init,
    // foreach_exti_irq) that the board does not use: masked before interrupts are enabled, so none
    // sits at priority byte 0 beside the backstop (A3.6's layout, spec ba97dbad; EXTI0 so was
    // irq_priorities_check's fault on emu 1b206b80). Only EXTI15_10 is the board's (DRDY line 10,
    // the CH394 INT# line 13), at P1 below.
    // SAFETY: a write of 1 bits to ICER0 clears those vectors' enables only (one store, as
    // NVIC::mask does per vector); every one of them is below 32 (UNUSED_EXTI, asserted).
    unsafe { (*cortex_m::peripheral::NVIC::PTR).icer[0].write(UNUSED_EXTI) };
    // The HAL init does not touch GPIO levels (feature gpio-init-analog is off); re-assert anyway,
    // all but the TX path pins (A3.6b: not written before the first check).
    safe::reassert_except_tx_path();
    console::init();
    // Time over flash operations, before the first one (timekeep.rs).
    g7250_board::flash::around_operation(keep_time);
    // The interrupt priorities (spec ba97dbad, A3.6; gate's review 232): the backstop's timer
    // (TIM6) alone at 0; DRDY's and the CH394 INT#'s EXTI15_10, embassy's time driver (TIM12,
    // TIM8_BRK_TIM12) and every DMA vector the HAL enables (Config's bdma_, dma_ and
    // mdma_interrupt_priority) at 1; the safety executor at 6. Set before interrupts are enabled,
    // so no line runs at its init priority (the time driver's TIM12 did, for a few instructions);
    // read back at every roll (irq_priorities_check).
    {
        use embassy_stm32::interrupt::{InterruptExt, Priority};
        embassy_stm32::interrupt::EXTI15_10.set_priority(Priority::P1);
        embassy_stm32::interrupt::TIM8_BRK_TIM12.set_priority(Priority::P1);
        embassy_stm32::interrupt::CEC.set_priority(Priority::P6);
    }
    // SAFETY: early_init cleared every enable and pending bit left by the previous stage.
    unsafe { cortex_m::interrupt::enable() };
    // The TX path check (A3.6b) on its own interrupt executor, above the thread-mode tasks: its
    // 5 ms period holds while main still blocks (store scan, init) and while a task runs long.
    // A3.6 "Stall while keyed" (0147 (b)): the backstop's own 1 ms timer interrupt, from here on.
    backstop::start();
    // The CW keyer's one-shot timer (cw_timer.rs, TIM7 at 2; spec's item (2), gate's (B)).
    cw_timer::start();
    let safety = SAFETY_EXECUTOR.start(embassy_stm32::interrupt::CEC);
    safety.spawn(tx_path().unwrap());
    // The log line of an unexpected stop carries this run's uptime (stop.rs).
    g7250_board::stop::set_uptime(|| crate::now_ms() as u32);
    // A processor watchdog reset seen at start-up, or a start the boot stage judged an unexpected
    // stop (0075 point 4; 0078): WDT_RESET_AT_START, class 1 (A3.5 "Entry"; HIS-13); its third
    // since power-on is escalated (counted over resets in persist.rs).
    // A3.6 "Stall while keyed" (0147 (b)): a stop of the backstop, `restart: stop keyed-stall` as
    // the previous run's last entry, raises INTERNAL_ERROR keyed-stall (class 2) in place of the
    // unexpected stop's WDT_RESET_AT_START (A3.5 "Entry", Table B8-3 code 19).
    if handover.is_some_and(|h| h.unexpected_stop) && stopped_keyed_stall() {
        fault::raise_internal(g7250_safety::fault::internal::KEYED_STALL);
    } else if flags.wdt_reset_at_start(handover.is_some_and(|h| h.unexpected_stop)) {
        fault::raise(g7250_safety::fault::code::WDT_RESET_AT_START);
    }

    // The cycle counter from here on, not only from the first flash operation, and before the
    // first refresh: wdg_gap_max_ms counts every refresh in cycles (flash::iwdg_refreshed_now;
    // the flash wait loop's too), and the load line's EXTI15_10 time (wakes::ExtiEnter,
    // ExtiLeave) reads it.
    g7250_board::flash::cycle_counter_on();
    let mut wd = IndependentWatchdog::new(p.IWDG1, wdg::TIMEOUT_MS * 1000);
    wd.unleash();
    wd.pet();
    g7250_board::flash::iwdg_refreshed_now();

    println!("");
    println!(
        "OpenG7250 main firmware {}.{}.{}{} rev {} slot {} (G7250-P2, board type 200)",
        FW_MAJOR,
        FW_MINOR,
        FW_BUILD,
        if FW_BETA { "-beta" } else { "" },
        env!("G7250_REV"),
        match SLOT {
            Slot::A => "A",
            Slot::B => "B",
        }
    );
    println!("app: reset cause {}", flags.cause().name());
    println!("app: TRIP_COUNT {} ({})", trips, if kept { "kept over the reset" } else { "power-on or not found: from 0" });
    // Non-volatile store in sector 7: boot counter (B10.2 item 5), secret, configuration,
    // calibration set. A store that cannot be opened is reported and the radio runs on defaults.
    let mut store = match g7250_store::Store::open(nv::BoardFlash::new(nv::writer_for(SLOT)), nv::writer_for(SLOT)) {
        Ok(s) => Some(s),
        Err(e) => {
            println!("app: FAULT store in sector 7 cannot be read ({:?}); running on defaults", e);
            None
        }
    };
    let boot_counter = match store.as_mut().map(|s| s.next_boot_counter()) {
        Some(Ok(n)) => n,
        Some(Err(e)) => {
            println!("app: FAULT boot counter not stored ({:?})", e);
            0
        }
        None => 0,
    };
    println!("app: boot counter {}", boot_counter);
    println!(
        "app: FPGA bus {} (bus pins {})",
        if g7250_safety::fpga_gate::permit().is_some() { "parameters cleared" } else { "closed: parameters not cleared (HIS 80); DDC0 not offered" },
        if g7250_safety::fpga_gate::permit().is_some() { "available" } else { "undriven" }
    );
    // Test build only: compact the store at every start, so that the emulator can cut power or
    // stretch the erase at any point of a compaction (docs/emulator-run.md, "Store").
    #[cfg(feature = "test-compact-at-start")]
    if let Some(s) = store.as_mut() {
        println!("app: TEST compaction: live sector {} generation {}", 6 + s.live_sector(), s.generation());
        match s.compact() {
            Ok(()) => println!("app: TEST compaction done: live sector {} generation {}", 6 + s.live_sector(), s.generation()),
            Err(e) => println!("app: TEST compaction FAILED ({:?})", e),
        }
    }
    // Test build only: fill the live store sector with copies of this start's boot-counter
    // record until 6 flash words stay unwritten, so that the next record of 64 bytes or more
    // (a first SET_FIRST_SECRET) compacts in its own request (T-A1-04, T-A1-16; emulator only).
    #[cfg(feature = "test-fill-store")]
    if let Some(s) = store.as_mut() {
        let r = s.fill_until_free(g7250_layout::FLASH_WORD, g7250_store::Kind::BootCounter, &boot_counter.to_le_bytes(), || {
            wd.pet();
            g7250_board::flash::iwdg_refreshed_now();
        });
        let unwritten = (g7250_layout::STORE_SECTORS[s.live_sector()].end - s.next_free_address()) / g7250_layout::FLASH_WORD;
        match r {
            Ok(n) => println!("app: TEST store filled: live sector {} generation {}, {} records added, {} words unwritten", 6 + s.live_sector(), s.generation(), n, unwritten),
            Err(e) => println!("app: TEST store fill FAILED ({:?})", e),
        }
    }
    // Transmit gate (F3). With no calibration the core can never arm.
    let tx = TxCore::new(boot_counter, &MEASURED);
    println!(
        "app: safe state {}; TX {} (record tx bit 1 = {}, bit 4 = {}); ATU bypass; watchdog {} ms",
        if safe::holds() { "held" } else { "NOT HELD" },
        if tx.calibrated() { "calibrated" } else { "NOT_CALIBRATED: every TX request is rejected" },
        tx.record_tx_bit1() as u8,
        tx.record_tx_bit4() as u8,
        wdg::TIMEOUT_MS
    );
    if tx.calibrated() {
        // Unreachable in this build; a calibrated build must not start without a review.
        panic!("calibrated build without a reviewed key path");
    }

    // The ADC1 metering inputs (PLAN 22; [HIS] HIS 85): set up once, read on demand (telemetry.rs).
    telemetry::init();

    spawner.spawn(watchdog(wd).unwrap());

    // Discovery byte 23 (B3.5): non-zero on a beta build, and on a measurement build whatever
    // FW_BETA (0105 addendum: byte 23 and the start lines show a measurement build).
    let id = g7250_proto::discovery::Identity { mac: [0; 6], fw_major: FW_MAJOR, fw_minor: FW_MINOR, beta: FW_BETA || cfg!(feature = "measurement") || cfg!(feature = "emu-keys") || cfg!(feature = "emu-ddc0"), num_ddc: 1 };
    let pins = net::NetPins { spi: p.SPI6, sck: p.PG13, mosi: p.PG14, miso: p.PG12, cs: p.PG15, rst: p.PB5, rx_dma: p.BDMA_CH0, tx_dma: p.BDMA_CH1, int: p.PC13, int_exti: p.EXTI13 };
    // In a static, not in the network task's future (once.rs; board/check-stack.py).
    static MGMT: once::Once<mgmt_init::MgmtInit> = once::Once::new();
    let mgmt = MGMT.init(mgmt_init::MgmtInit::new(store, tx.arm_state_reg(), SLOT, flags.cause()));
    // The log ring goes on where the boot stage left it.
    let log = g7250_board::logmem::open(handover.is_none()).0;
    // SPI1 and its pins, kept by their one owner for the first transfer (M4 S2-5); nothing
    // moves until then.
    spi1::install(p.SPI1, p.PG11, p.PD7);
    // RF_PATH_TEST's outputs (0125 (a)), measurement builds only: chain A over SPI1 (at once:
    // 0x00 latched first) and chain A's latch.
    #[cfg(feature = "measurement")]
    rf_path::install();
    // The PA DAC's SPI2 and pins, kept for its first write (M4 S2-3); nothing moves until then.
    pa_dac::install(p.SPI2, p.PB13, p.PB15, p.PB12);
    spawner.spawn(net::run(pins, id, mgmt, tx, log).unwrap());
    // From here the console no longer blocks: lines go into a ring that the net loop and this
    // task pump into the USART FIFO (0054: a blocking line costs about 5 ms).
    console::set_buffered(true);
    spawner.spawn(console_pump().unwrap());

    let mut n: u64 = 0;
    let mut tick = Ticker::every(Duration::from_secs(1));
    // The trial's limit wakes this task at its time, not at the next tick (0073 point 2).
    let limit = Instant::from_millis(g7250_update::trial::LIMIT_MS);
    loop {
        if update::trial_pending() && crate::now() < limit {
            if let embassy_futures::select::Either::Second(()) = embassy_futures::select::select(tick.next(), Timer::at(limit)).await {
                trial_limit();
                continue;
            }
        } else {
            tick.next().await;
        }
        let t0 = crate::now();
        wakes::roll();
        rx::dl1_report();
        n += 1;
        // Here too, not only in the network task, so that it also holds when the network never
        // comes up.
        trial_limit();
        // At every roll from the second on (gate's 232 N1: a line embassy enables later, at its
        // first use, is caught within a second, not only those enabled by start).
        if n >= 2 {
            irq_priorities_check();
        }
        if n.is_multiple_of(10) {
            println!("app: alive {} s", crate::now().as_secs());
        }
        wakes::note(wakes::Task::Main, crate::since(t0).as_micros());
    }
}

/// Whether the previous run ended on the backstop's stop (A3.6 "Stall while keyed", 0147 (b)):
/// the entry just before this run's first, the boot stage's `start after ...`, is
/// `restart: stop keyed-stall`. A lost or empty log reads as not (the unexpected stop's
/// WDT_RESET_AT_START then, the safe side, as 0147 says).
fn stopped_keyed_stall() -> bool {
    let mut found = false;
    g7250_board::logmem::last(|r| {
        let (a, b) = r.range();
        let mut q = b;
        while q != a {
            q = q.wrapping_sub(1);
            if r.entry(q).is_some_and(|e| e.text().starts_with(b"start after ")) {
                found = q != a && r.entry(q.wrapping_sub(1)).is_some_and(|e| g7250_safety::kept::is_keyed_stall(e.text()));
                return;
            }
        }
    });
    found
}

/// Supply not as HIS 10 says (the boot stage should have stopped already): no HAL init, no
/// network, no transmit; the same fault line as the boot stage, once per second (spec A3.5a;
/// 0040). Safe state held, CH394 RST# still low, watchdog refreshed (the boot stage started it).
fn hold_without_hal(o: g7250_safety::supply::Outcome) -> ! {
    console::init();
    let mut line = [0u8; g7250_safety::supply::FAULT_LINE_MAX];
    let n = g7250_safety::supply::fault_line(o, &mut line).unwrap_or(0);
    loop {
        console::write_bytes(&line[..n]);
        for _ in 0..10 {
            console::wait_100ms();
            safe::reassert();
            wdg::refresh();
        }
    }
}

/// Steps 4-5 of a commanded reset (A1.9): relays to the A3.6 state, for a factory reset the
/// Table A1-4 items in the store (A1.6a), the reason as the last log entry (0068), then the reset.
pub fn safe_reset(mgmt: &mut mgmt_init::MgmtInit, reason: Reason) -> ! {
    safe::reassert();
    if reason == Reason::FactoryReset {
        if let Err(e) = mgmt_init::factory_reset_store(mgmt) {
            println!("app: FAULT factory reset of the store failed ({})", e);
            let up = crate::now_ms() as u32;
            g7250_board::logmem::last(|r| r.log(up, format_args!("store: factory reset not finished; the next start finishes it")));
        }
        // Each compaction of the reset, with its cause (0104 point 2), kept over the reset.
        while let Some(c) = mgmt.store.as_mut().and_then(|s| s.take_compaction()) {
            println!("app: {}", c.line());
            let up = crate::now_ms() as u32;
            g7250_board::logmem::last(|r| r.log(up, format_args!("{}", c.line())));
        }
        if let Some(k) = mgmt.store.as_mut().map(|s| s.take_lost_compactions()).filter(|&k| k > 0) {
            let up = crate::now_ms() as u32;
            g7250_board::logmem::last(|r| r.log(up, format_args!("store: compaction (and {k} more)")));
        }
    }
    commanded_reset(reason)
}

/// A trial not confirmed 60 s after its start: commanded reset, the boot stage starts the
/// previous image (A1.8 U-6; 0044). Called by the main task at the limit and once a second, and
/// by the network task on every pass before it reads a management request, so that a limit that
/// fell due during flash work acts before a request received meanwhile (0073 point 2). Nothing
/// is keyed in this build (no RF to wait for).
pub fn trial_limit() {
    if update::trial_state().limit_due(crate::now_ms()) {
        println!("app: FAULT trial image not confirmed 60 s after start; restarting into the previous image");
        safe::reassert();
        commanded_reset(Reason::TrialUnconfirmed);
    }
}

/// The reason, then the reset; the caller has put the relays in the A3.6 state.
fn commanded_reset(reason: Reason) -> ! {
    let up = crate::now_ms() as u32;
    let mut seq = None;
    g7250_board::logmem::last(|r| {
        reason.log(r, up);
        seq = Some(r.range().1.wrapping_sub(1));
    });
    println!("app: commanded reset ({:?})", reason);
    console::flush();
    // The last write before the reset: the commanded-reset word naming the reason line (A1.7;
    // 0078). Nothing may log after it.
    if let Some(s) = seq {
        g7250_board::persist::set_commanded(s);
    }
    cortex_m::peripheral::SCB::sys_reset()
}

/// The boot stage's handover of this start, for the TX path task.
static HANDOVER: cortex_m::interrupt::Mutex<core::cell::Cell<Option<g7250_board::persist::Handover>>> = cortex_m::interrupt::Mutex::new(core::cell::Cell::new(None));

/// Moves buffered console output into the USART FIFO when the net loop does not (idle times).
static CONSOLE_OUT: embassy_sync::signal::Signal<embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex, ()> = embassy_sync::signal::Signal::new();

/// The executor of the TX path check: interrupt CEC (no CEC in this product), priority 6.
static SAFETY_EXECUTOR: embassy_executor::InterruptExecutor = embassy_executor::InterruptExecutor::new();

/// A3.6 "Stall while keyed": the backstop's 1 ms tick (backstop.rs), priority 0.
#[interrupt]
#[allow(non_snake_case)]
fn TIM6_DAC() {
    backstop::on_tick();
}

/// Every enabled interrupt read back, at each roll (spec ba97dbad; gate's review 232 and its N1):
/// none but the backstop's TIM6 at priority 0. Another one is logged once and raises
/// INTERNAL_ERROR irq-priority (latched).
fn irq_priorities_check() {
    static SEEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    use cortex_m::interrupt::InterruptNumber;
    let tim6 = embassy_stm32::interrupt::TIM6_DAC.number() as usize;
    let tim7 = embassy_stm32::interrupt::TIM7.number() as usize;
    let cec = embassy_stm32::interrupt::CEC.number() as usize;
    // SAFETY: reads of the NVIC's enable and priority registers.
    let nvic = unsafe { &*cortex_m::peripheral::NVIC::PTR };
    for w in 0..8 {
        let on = nvic.iser[w].read();
        for b in 0..32 {
            let n = w * 32 + b;
            if on & (1 << b) != 0 && nvic.ipr[n].read() != g7250_safety::backstop::irq_priority_byte(n == tim6, n == tim7, n == cec) && !SEEN.swap(true, core::sync::atomic::Ordering::Relaxed) {
                println!("app: FAULT interrupt {} at priority byte {} (the layout: TIM6 0, TIM7 2, CEC 6, the rest 1)", n, nvic.ipr[n].read());
                fault::raise_internal(g7250_safety::fault::internal::IRQ_PRIORITY);
            }
        }
    }
}

/// The CW keyer's edge (cw_timer.rs), priority 2.
#[interrupt]
#[allow(non_snake_case)]
fn TIM7() {
    cw_timer::on_tick();
}

#[interrupt]
#[allow(non_snake_case)]
unsafe fn CEC() {
    // SAFETY: the interrupt of SAFETY_EXECUTOR only.
    unsafe { SAFETY_EXECUTOR.on_interrupt() }
}

/// Microseconds from the boot stage's start to the first TX path check (GET_STATS
/// `tx_check_1st_us`; 0066 addendum).
pub static TX_CHECK_FIRST_US: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The TX path check (A3.6b; 0066; 0088 (a)): every 5 ms while not keyed (armed or not), the TX-side pins'
/// configuration and input registers against the safe state; a mismatch over every check for
/// 10 ms raises TX_PATH_NOT_BLOCKED (class 2), sets the safe state again, and stays in the fault.
#[embassy_executor::task]
async fn tx_path() {
    use g7250_safety::txpath::{Check, PERIOD_MS};
    let mut c = Check::new();
    let mut t = Ticker::every(Duration::from_millis(PERIOD_MS));
    // The boot stage's check (A3.6b; 0066 addendum): its first time, a fault it found, a
    // mismatch run still open at the jump (counted on from its start).
    let first = safe::us_since_boot_stage();
    match cortex_m::interrupt::free(|cs| HANDOVER.borrow(cs).get()) {
        Some(h) => {
            TX_CHECK_FIRST_US.store(h.first_check_us, core::sync::atomic::Ordering::Relaxed);
            let pin = |i: u8| {
                let (port, pin, _) = g7250_safety::txpath::PINS[(i & 0x7F) as usize];
                let what = if i & 0x80 != 0 { g7250_safety::txpath::Comparison::Configuration } else { g7250_safety::txpath::Comparison::PinLevel };
                g7250_safety::txpath::Mismatch { port, pin, what }
            };
            if let Some(i) = h.fault {
                safe::reassert();
                fault::set_detail(pin(i));
                fault::raise(g7250_safety::fault::code::TX_PATH_NOT_BLOCKED);
                println!("app: FAULT TX path not blocked (seen by the boot stage)");
            } else if let Some((_, since_ms)) = h.open {
                let now_boot_ms = (first / 1000) as u64;
                let open_ms = now_boot_ms.saturating_sub(since_ms as u64);
                let _ = c.after_flash(crate::now_ms(), false, Some(open_ms));
            }
        }
        // No boot stage handover (a start without it): the time of this first check.
        None => TX_CHECK_FIRST_US.store(first, core::sync::atomic::Ordering::Relaxed),
    }
    // A check when a flash operation ends (0066 addendum (a)), besides the 5 ms period.
    g7250_board::flash::on_operation_end(|| FLASH_ENDED.signal(()));
    loop {
        let open = safe::tx_check_paused();
        let t0 = crate::now();
        let now = t0.as_millis();
        // The wait-loop samples of flash work since the last check: a mismatch they saw for
        // 10 ms is the fault now; one open at the end counts from its first sample.
        let mut held = None;
        if let Some((h, o)) = g7250_board::flash::take_samples() {
            let open_ms = o.map(|(cyc, _)| (cyc / (console::CORE_HZ / 1000)) as u64);
            if c.after_flash(now, h.is_some(), open_ms) {
                held = h;
            }
        }
        let seen = if open { None } else { safe::tx_path_mismatch() };
        let from_flash = held.map(|i| {
            let (port, pin, _) = g7250_safety::txpath::PINS[(i & 0x7F) as usize];
            let what = if i & 0x80 != 0 { g7250_safety::txpath::Comparison::Configuration } else { g7250_safety::txpath::Comparison::PinLevel };
            g7250_safety::txpath::Mismatch { port, pin, what }
        });
        if let Some(m) = from_flash.or_else(|| c.observe(now, open, seen)) {
            safe::reassert();
            fault::set_detail(m);
            if fault::raise(g7250_safety::fault::code::TX_PATH_NOT_BLOCKED) {
                println!("app: FAULT TX path not blocked: P{:?}{} {:?}", m.port, m.pin, m.what);
            }
        }
        wakes::note(wakes::Task::TxPath, crate::since(t0).as_micros());
        // After flash work the period starts again: the ticks missed while it ran are over (time
        // goes on over it), and one check each would only hold up the other tasks.
        if let embassy_futures::select::Either::First(()) = embassy_futures::select::select(FLASH_ENDED.wait(), t.next()).await {
            t.reset();
        }
    }
}

/// The time driver's registers for `g7250_safety::timekeep`.
struct DriverClock;

impl g7250_safety::timekeep::Clock for DriverClock {
    fn cnt(&mut self) -> u16 {
        embassy_stm32::g7250::cnt()
    }
    fn flags(&mut self) -> (bool, bool) {
        embassy_stm32::g7250::flags()
    }
    fn clear_flags(&mut self) {
        embassy_stm32::g7250::clear_flags()
    }
    fn period(&mut self) -> u32 {
        embassy_stm32::g7250::period()
    }
    fn set_period(&mut self, p: u32) {
        embassy_stm32::g7250::set_period(p)
    }
    fn cycles(&mut self) -> u32 {
        g7250_board::flash::cycles_now()
    }
}

/// Around every erase and program, with interrupts masked: the time goes on over it, and no
/// FPGA bus cycle is open across it (B2.3 "during flash work"; fpga::hold_for_flash).
fn keep_time(op: &mut dyn FnMut()) {
    fpga::hold_for_flash();
    let m = g7250_safety::timekeep::begin(&mut DriverClock);
    op();
    g7250_safety::timekeep::end(&mut DriverClock, &m);
}

/// The time since `t`, 0 if `t` lies ahead (fw-m2's N1 on 7ceae91b): embassy-time subtracts its
/// ticks unchecked and overflow-checks cover it, so `Instant::elapsed()` and `Instant - Instant`
/// panic if the time ever steps back. timekeep keeps it monotonic; this keeps a step from being a
/// stop all the same (T-A1-85 on 3f4508ed).
/// embassy_time's Instant::now, out of line: called from about 130 places, it was inlined at
/// each (about 36 bytes a site, 4.8 KB in all; the flash budget, fw-m4 20 Dec). The same clock.
#[inline(never)]
pub(crate) fn now() -> embassy_time::Instant {
    embassy_time::Instant::now()
}

/// [`now`] in milliseconds, out of line (as_millis' division at each of about 90 places, 1.2 KB).
#[inline(never)]
pub(crate) fn now_ms() -> u64 {
    now().as_millis()
}

/// Not inlined (15 places, about 57 bytes each; the flash budget).
#[inline(never)]
pub(crate) fn since(t: embassy_time::Instant) -> embassy_time::Duration {
    crate::now().saturating_duration_since(t)
}

/// A timer `ms` from now, out of line: embassy_time's Timer::after_millis was inlined at about
/// 18 places, about 48 bytes each (flash savings item 3, openg7250 on the flash at 87.7 %). The
/// same timer: its deadline is taken at the call, as before.
#[inline(never)]
pub(crate) fn after_ms(ms: u64) -> embassy_time::Timer {
    embassy_time::Timer::after_millis(ms)
}

const _: () = assert!(console::CORE_HZ == g7250_safety::timekeep::CYCLES_PER_US * 1_000_000);
// The flash limit and the wait for a late end after it (until the watchdog at most) are inside
// the span timekeep trusts the cycle counter for.
const _: () = assert!(((g7250_board::flash::LIMIT_MS + wdg::TIMEOUT_MS) as u64) * 1000 < g7250_safety::timekeep::MAX_SPAN_US as u64);

/// Signalled by the flash driver after every erase or program.
static FLASH_ENDED: embassy_sync::signal::Signal<embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex, ()> = embassy_sync::signal::Signal::new();

/// Waits for buffered output (the console's hook), then moves it into the USART FIFO; a timer
/// only while bytes wait for FIFO room (16 bytes at 115 200 Bd take about 1.4 ms). No periodic
/// wake while nothing is printed (WFE; emulator time.advance).
#[embassy_executor::task]
async fn console_pump() {
    console::on_output(|| CONSOLE_OUT.signal(()));
    loop {
        if !console::pending() {
            CONSOLE_OUT.wait().await;
        }
        let t0 = crate::now();
        console::pump();
        wakes::note(wakes::Task::Console, crate::since(t0).as_micros());
        if console::pending() {
            after_ms(1).await;
        }
    }
}

/// The application's own stop (A3.6 "Unexpected stop of the firmware"; 0075): pins, the
/// commanded-reset word cleared, `restart: stop panic`, a reset within 10 ms. No panic text.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    g7250_board::stop::stop("panic")
}
