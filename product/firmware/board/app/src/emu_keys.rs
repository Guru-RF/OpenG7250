// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The emulator keying build's two reads (0129 (a); `g7250_safety::emu_keys`, host-tested): the
//! emulator's identity word, read at every key by `BoardRf::key`, and T-A3-80's RF-off word, read
//! by the no-op RF off. Only in the emu-keys build (main.rs's `mod` line). Both addresses are
//! undefined space inside the PWR block: a 32-bit read returns 0 on the Main, with no bus error
//! (VERIFIED), and has no side effect (HIGH) ([HIS] HIS 10, his/next d3da8b9e).

/// The word at `g7250_safety::emu_keys::IDENTITY_ADDR`.
pub fn identity_word() -> u32 {
    // SAFETY: an aligned 32-bit read of undefined space inside the PWR block ([HIS] HIS 10,
    // d3da8b9e: reads 0 on the Main with no bus error, VERIFIED; no side effect, HIGH).
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::IDENTITY_ADDR as *const u32) }
}

/// The word at `g7250_safety::emu_keys::RF_OFF_FAIL_ADDR` (PWR offset 0x3F8: reads 0 on the Main,
/// [HIS] HIS 10, his/next d3da8b9e).
pub fn rf_off_word() -> u32 {
    // SAFETY: as identity_word.
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::RF_OFF_FAIL_ADDR as *const u32) }
}

/// The CW elements as stored to the observation word (`g7250_safety::emu_keys::Elements`).
static ELEMENTS: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::emu_keys::Elements>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::emu_keys::Elements::new()));

/// A CW element started (`true`) or ended (spec c8e72a5e, Annex P "Emulator keying build"): its
/// word stored to `g7250_safety::emu_keys::ELEMENT_ADDR` at once, in the call where the keyer
/// decided it (KeyPath::run_keyer through Keyer::cw_element), or at the unkey before RF off for an
/// element cut short (BoardRf::unkey). Only behind the identity read just before the store: with
/// the identity absent nothing is stored (on a radio the address may not exist). Nothing goes to
/// the DUC.
pub fn element(on: bool) {
    let us = crate::now().as_micros();
    let word = cortex_m::interrupt::free(|cs| {
        let c = ELEMENTS.borrow(cs);
        let mut e = c.get();
        let w = e.change(on, us);
        c.set(e);
        w
    });
    if let Some(w) = word
        && g7250_safety::emu_keys::may_key(identity_word())
    {
        // SAFETY: an aligned 32-bit store to undefined space inside the PWR block, made only with
        // the emulator's identity read there just before (so on the emulator, whose PWR model
        // takes it); never on a radio, which reads 0 at the identity address ([HIS] HIS 10).
        unsafe { core::ptr::write_volatile(g7250_safety::emu_keys::ELEMENT_ADDR as *mut u32, w) }
    }
}

/// Whether the stored set calibrates TX in this build, for the start log and after every
/// calibration write (emu's trial of 20fd60e6: the start line's NOT_CALIBRATED comes from the
/// factory state, before the stored set is read, and nothing said whether the set lifted it).
/// The build holds the board values (0129 (a)); the unit values come only from a stored set,
/// which the emulator bench writes with `SET_CALIBRATION`. Text under "emu-keys build:", which
/// check-no-test-text.py keeps out of every other image; the caller adds the "TEST " marker (its
/// literal is what the source check reads), and each line with it fits a log entry (72 bytes).
pub fn tx_line(set: &[u8], out: impl FnOnce(core::fmt::Arguments)) {
    match g7250_radio::calset::tx_first_missing(set) {
        None => out(format_args!("emu-keys build: TX calibrated by the stored set")),
        Some(id) => out(format_args!("emu-keys build: TX NOT_CALIBRATED, stored set lacks {id}")),
    }
}

/// The emulator's identity as read now, once per start, so the log shows it before any key; the
/// key path still reads it at every key (`BoardRf::key`; 0129 (a) item 2).
pub fn identity_line(out: impl FnOnce(core::fmt::Arguments)) {
    let w = identity_word();
    if g7250_safety::emu_keys::may_key(w) {
        out(format_args!("emu-keys build: identity {w:#010x} present"))
    } else {
        out(format_args!("emu-keys build: identity {w:#010x} absent, nothing keys"))
    }
}

/// A key refused without the identity, not yet logged: the net task logs it (net.rs, its log
/// ring), as the fault module's entries.
static NOT_KEYED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Told once per start (fw-m2's review of f3f844ff, K1: a held PTT would print at the pass rate).
static TOLD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The key path refused a key without the identity: true the first time this start, when the
/// refusal is printed and logged; later refusals are neither.
pub fn note_not_keyed() -> bool {
    let first = !TOLD.swap(true, core::sync::atomic::Ordering::Relaxed);
    if first {
        NOT_KEYED.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    first
}

/// Whether a key was refused without the identity since the last call.
pub fn take_not_keyed() -> bool {
    NOT_KEYED.swap(false, core::sync::atomic::Ordering::Relaxed)
}

/// The FPGA steps this build makes no-ops (the FPGA gate closed), logged by the net task.
#[derive(Clone, Copy)]
pub enum Noop {
    Send = 0,
    SendReleased = 1,
    RfDelay = 2,
    TxEnable = 3,
    RfOff = 4,
}

impl Noop {
    pub const ALL: [Noop; 5] = [Noop::Send, Noop::SendReleased, Noop::RfDelay, Noop::TxEnable, Noop::RfOff];
    pub const fn text(self) -> &'static str {
        match self {
            Noop::Send => "SEND asserted",
            Noop::SendReleased => "SEND released",
            Noop::RfDelay => "RF delay (DUC byte 13)",
            Noop::TxEnable => "FPGA transmit enable on",
            Noop::RfOff => "RF off",
        }
    }
}

/// The no-op steps taken since the net task's last pass, one bit each.
static NOOPS: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

/// A no-op FPGA step was taken.
pub fn note_noop(n: Noop) {
    NOOPS.fetch_or(1 << n as u8, core::sync::atomic::Ordering::Relaxed);
}

/// The no-op steps taken since the last call.
pub fn take_noops() -> u8 {
    NOOPS.swap(0, core::sync::atomic::Ordering::Relaxed)
}

/// The steps taken since the net task's last pass, in order (T-A3-80; g7250_safety::emu_keys::
/// StepQueue, host-tested).
static STEPS: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::emu_keys::StepQueue>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::emu_keys::StepQueue::new()));
/// What the log takes of the RF off attempts (g7250_safety::emu_keys::RfOffNotes, host-tested):
/// nothing for a failed retry, so a long RF-off failure keeps its entries in the ring.
static RF_OFF_NOTES: cortex_m::interrupt::Mutex<core::cell::Cell<g7250_safety::emu_keys::RfOffNotes>> =
    cortex_m::interrupt::Mutex::new(core::cell::Cell::new(g7250_safety::emu_keys::RfOffNotes::new()));

fn rf_off_logs_attempt() -> bool {
    cortex_m::interrupt::free(|cs| RF_OFF_NOTES.borrow(cs).get().logs_attempt())
}

/// A step taken now.
pub fn note_step(s: g7250_safety::emu_keys::Step) {
    cortex_m::interrupt::free(|cs| {
        let c = STEPS.borrow(cs);
        let mut q = c.get();
        q.push(s);
        c.set(q);
    });
}

/// The RF off step, taken now: logged unless a failed RF off is being retried.
pub fn note_rf_off() {
    if rf_off_logs_attempt() {
        note_step(g7250_safety::emu_keys::Step::RfOff);
    }
}

/// RF off's FPGA no-op, taken now: logged as note_rf_off is (one line per pass with a retry
/// pushed the burst's entries out of the ring on emu's rerun of T-A3-80).
pub fn note_rf_off_noop() {
    if rf_off_logs_attempt() {
        note_noop(Noop::RfOff);
    }
}

/// RF off's result: its first failure is logged, a retry that takes logs rf-off.
pub fn note_rf_off_result(took: bool) {
    let step = cortex_m::interrupt::free(|cs| {
        let c = RF_OFF_NOTES.borrow(cs);
        let mut n = c.get();
        let s = n.result(took);
        c.set(n);
        s
    });
    if let Some(s) = step {
        note_step(s);
    }
}

/// The steps in order, then an overflow entry if any (the net task, before the pass's faults).
pub fn drain_steps(f: impl FnMut(g7250_safety::emu_keys::Logged)) {
    let mut q = cortex_m::interrupt::free(|cs| STEPS.borrow(cs).take());
    q.drain(f);
}
