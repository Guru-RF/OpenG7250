// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The emulator keying build's PTT sequence of emu's trial on 23df38ce (T-A3-80, T-A3-74; 0129
//! (a)), on the host: tb's simulated calibration set as the bench writes it with
//! `SET_CALIBRATION` (P-RF-2 t_settle 20 ms beside the build's P-RF-3, t_rf_off 30 ms), the arm,
//! a run packet, then the High Priority packet with PTT set (byte 4 from 0x01 to 0x03), and a
//! pass every ms, through the key path and a board that does what main.rs's `BoardRf` does with
//! `keyseq::KeyRun`, `UnkeyRun`, `ChainALatch` and `DriveWriter`.
//!
//! What it shows: the PTT edge takes no key step. Its first board action is the relays' TX state,
//! whose chain A frame is the image's first SPI1 transfer (`BoardRf::relay_state`,
//! `spi1::shift_then`). The key sequence follows after t_settle, and the whole key and unkey run
//! through with these values without a panic. The image's panic came 0.2 ms after the edge, before
//! any output moved: in SPI1's first bring-up (the driver reads the kernel clock mux back and
//! panics when it does not read per_ck), which main.rs's `spi123_clock_ok` now checks first.
#![cfg(feature = "emu-keys")]

use g7250_radio::calset;
use g7250_safety::keypath::{KeyPath, Keyer, Requests, DSP_CLOCK_HZ};
use g7250_safety::keyseq::{self, ChainALatch, DriveWriter, KeyProgress, KeyRun, KeyStep, SeqActuator, UnkeyRun, UnkeyStep, IN_FORCE};
use g7250_safety::relays::{PathState, Timing};
use g7250_safety::tx::{self, ArmContext, ArmOutcome, KeyContext, KeyPermit, RfActuator, Source, TxCore, MEASURED};

/// main.rs's emu-keys CHAIN_A_BITS: band i's TX low-pass bit min(i, 6) (simulated P-RF-1).
fn chain_a_bits() -> [Option<u8>; g7250_radio::record::TX_BANDS.len()] {
    let mut b = [None; g7250_radio::record::TX_BANDS.len()];
    for (i, x) in b.iter_mut().enumerate() {
        *x = Some(if i < 6 { i as u8 } else { 6 });
    }
    b
}

/// The board's steps in the order taken.
#[derive(Default)]
struct Seq {
    log: std::vec::Vec<std::string::String>,
}

impl SeqActuator for Seq {
    fn pins_out(&mut self) {
        self.log.push("pins_out".into());
    }
    fn pins_back(&mut self) {
        self.log.push("pins_back".into());
    }
    fn key_step(&mut self, s: KeyStep) -> bool {
        self.log.push(std::format!("{s:?}"));
        true
    }
    fn unkey_step(&mut self, s: UnkeyStep) {
        self.log.push(std::format!("{s:?}"));
    }
    fn bias_safe(&mut self) {
        self.log.push("bias_safe".into());
    }
    fn rf_off(&mut self) -> bool {
        self.unkey_step(UnkeyStep::RfOff);
        true
    }
}

/// main.rs's `BoardRf` with its statics as fields; `now_us` is the board's clock.
#[derive(Default)]
struct Board {
    seq: Seq,
    now_us: u64,
    key_run: KeyRun,
    unkey: UnkeyRun,
    chain_a: ChainALatch,
    drive: DriveWriter,
    timing: Option<Timing>,
    /// DAC channel 1's code written at the key sequence's RF step, before RF.
    rf_code: Option<u16>,
    spi1_frames: u32,
    /// SPI1 refuses every transfer (spi1::shift_then false: its kernel clock mux not as set, or
    /// TXC late): chain A is never latched.
    spi1_refused: bool,
}

impl RfActuator for Board {
    fn unkey(&mut self) {
        let tr_at = core::mem::replace(&mut self.key_run, KeyRun::new()).settle_end_us();
        let rf_was_on = self.drive.rf_reached();
        self.drive.at_unkey();
        let t = self.timing;
        assert!(self.unkey.start(&mut self.seq, self.now_us, t.as_ref(), rf_was_on, tr_at), "RF off took");
    }
}

impl Keyer for Board {
    fn key(&mut self, _permit: &KeyPermit<'_>) -> bool {
        if self.unkey.pending() || self.unkey.rf_off_owed() {
            return false;
        }
        let out = if self.chain_a.may_key() {
            let t = self.timing;
            self.key_run.start(&IN_FORCE, t.as_ref(), &mut self.seq, self.now_us)
        } else {
            self.key_run.abandon();
            Err(keyseq::KeyStop::FactsPending)
        };
        if out == Ok(KeyProgress::Keyed) {
            self.rf_code = Some(self.drive.before_rf());
        }
        out == Ok(KeyProgress::Keyed)
    }
    fn key_pending(&self) -> bool {
        self.key_run.pending()
    }
    fn cw_element(&mut self, _on: bool) {}
    fn atu_step(&mut self, _now_ms: u64) -> Option<bool> {
        Some(false)
    }
    fn relay_state(&mut self, state: PathState) {
        if self.chain_a.on_state(state, &chain_a_bits()).is_some() {
            // The image's first SPI1 transfer: spi1::shift_then brings SPI1 up here.
            self.seq.log.push(std::format!("spi1 chain A frame for {state:?}"));
            self.spi1_frames += 1;
            self.chain_a.latched(!self.spi1_refused);
        }
    }
    fn unkey_poll(&mut self, now_ms: u64, fwd_mw: Option<u32>) {
        let _ = self.unkey.poll(&mut self.seq, now_ms * 1000, fwd_mw);
    }
    fn key_timing(&mut self, timing: Option<Timing>) {
        self.timing = timing;
    }
    fn drive_level(&mut self, level: u8) {
        let _ = self.drive.set(level);
    }
}

/// A `SET_CALIBRATION` payload with the given entries (A1.12; Table M-1).
fn set(entries: &[(&str, std::vec::Vec<u8>)]) -> std::vec::Vec<u8> {
    let mut s = std::vec![0, 0, 0, 1, 3, b'e', b'm', b'u'];
    for (id, v) in entries {
        s.push(id.len() as u8);
        s.extend_from_slice(id.as_bytes());
        s.extend_from_slice(&(v.len() as u16).to_be_bytes());
        s.extend_from_slice(v);
    }
    s
}

/// tb's simulated unit values in Table P-1's encodings where the key path reads them (P-RF-2
/// t_settle 20 ms, re-command allowed; P-PWR-1 drive 255 to 150 W; P-PWR-5 bias codes 1, 2, 3),
/// the rest valid placeholders (tests/rf_not_keyed.rs's P-SEN-1, calset's test values).
fn tb_set() -> std::vec::Vec<u8> {
    // Detector kind 1, a PEP detector, as tb's simulated P-SEN-1 ("PEP without envelope").
    let mut sen1 = std::vec![1u8, 1, 0b1011];
    sen1.extend_from_slice(&4095u16.to_be_bytes());
    sen1.extend_from_slice(&20_000_000u32.to_be_bytes());
    sen1.push(1);
    for c in [10_000_000u32, 1_000_000, 10_000_000, 1_000_000, 0, 0] {
        sen1.extend_from_slice(&c.to_be_bytes());
    }
    let mut rx2 = std::vec![0u8, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
    rx2.extend_from_slice(&[0; 10]);
    let mut sen6 = std::vec![1u8, 5, 0, 0];
    sen6.extend_from_slice(&(-100i32).to_be_bytes());
    sen6.extend_from_slice(&7_326_008i32.to_be_bytes());
    set(&[
        ("P-RF-2", std::vec![0, 0, 0x4E, 0x20, 1]),
        ("P-PWR-1", std::vec![1, 2, 0, 0, 0, 0, 0, 255, 0, 2, 0x49, 0xF0]),
        ("P-PWR-5", std::vec![0, 1, 0, 2, 0, 3]),
        ("P-SEN-1", sen1),
        ("P-SEN-3", std::vec![0, 0, 0, 100, 0, 0, 0, 10, 0, 0, 0, 10]),
        ("P-SEN-6", sen6),
        ("P-RX-2", rx2),
    ])
}

/// The DUC0 phase word of `hz` (B3.8), rounded up so that `phase_to_hz` gives `hz` back.
fn phase(hz: u64) -> u32 {
    (hz << 32).div_ceil(DSP_CLOCK_HZ) as u32
}

/// tb's set in force, the relays from it, the key path open for 14.2 MHz, armed: as the emu-keys
/// image stands after the bench's SET_CALIBRATION and arm.
fn armed(b: &mut Board) -> (KeyPath, TxCore, KeyContext) {
    let stored = tb_set();
    assert_eq!(calset::tx_first_missing(&stored), None, "tb's set calibrates the emu-keys build");
    let mut tx = TxCore::new(1, &MEASURED);
    assert!(tx.set_measured(&calset::measured_of_set(&stored)));
    let relays = calset::relays_of_set(&stored).expect("P-RF-2 of the set and the build's P-RF-3");
    let mut key = KeyPath::new();
    key.set_closed_bands(0);
    key.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
    key.set_relays(Some(relays));
    // p2.rs calibration_changed: P-PWR-1's maps from the set (0085).
    key.set_drive_maps(calset::drive_maps_of_set(&stored));
    // p2.rs calibration_changed: the forward-power row (live in this build: tb's P-SEN-1 with the
    // build's simulated P-PWR-2 and P-PWR-3).
    key.limits.set_fwd(calset::fwd_limits_of_set(&stored));
    assert!(key.limits.fwd_row().is_some(), "the emu-keys build's row is live");
    key.pa_enable(true, &mut tx, b);
    let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
    let v = tx.token() ^ tx::ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm, b), ArmOutcome::Armed);
    let ctx = KeyContext { freq_in_range: key.state_of(HZ).is_some(), pa_enabled: true, mode_class_declared: true, limit_mw: 100_000, class: Some(g7250_safety::limits::ModeClass::Ssb), ..Default::default() };
    assert!(ctx.freq_in_range, "14.2 MHz is a TX range");
    (key, tx, ctx)
}

const HZ: u64 = 14_200_000;

/// A High Priority packet's requests: PTT, DUC0 at 14.2 MHz, drive 255 (byte 345), sequence
/// number `seq`.
fn hp(seq: u32, ptt: bool) -> Requests {
    Requests { ptt, duc0: Some(phase(HZ)), seq, drive: Some(255), ..Default::default() }
}

#[test]
fn the_emu_keys_ptt_sequence_commands_the_relays_first_then_keys_after_t_settle_and_unkeys_without_a_panic_23df38ce_trial() {
    let mut b = Board::default();
    let (mut key, mut tx, ctx) = armed(&mut b);
    let pass = |key: &mut KeyPath, tx: &mut TxCore, b: &mut Board, ms: u64| {
        b.now_us = ms * 1000;
        key.tick(ms, 1000, 60_000, tx, b);
        key.poll_relays(ms, tx, &ctx, b);
    };

    // The run packet (byte 4 0x01): nothing keys, no step.
    let t0 = 1000;
    b.now_us = t0 * 1000;
    key.on_high_priority(hp(1, false), t0, &mut tx, &ctx, &mut b);
    let before = b.seq.log.len();
    assert!(b.seq.log.iter().all(|l| l.starts_with("spi1")), "{:?}", b.seq.log);
    // The PTT packet (byte 4 0x03), 0.44 s later as in T-A3-80: the edge commands the relays to
    // the band's TX state, whose chain A frame goes out on SPI1, and takes no key step.
    let t1 = t0 + 440;
    b.now_us = t1 * 1000;
    key.on_high_priority(hp(2, true), t1, &mut tx, &ctx, &mut b);
    assert_eq!(key.relay_wait(), Some(Source::Ptt), "the edge waits t_settle for the relays");
    let at_edge: std::vec::Vec<_> = b.seq.log[before..].to_vec();
    assert_eq!(at_edge.len(), 1, "{at_edge:?}");
    assert!(at_edge[0].starts_with("spi1 chain A frame for Tx("), "the edge's only board action: {at_edge:?}");
    assert!(b.chain_a.may_key());

    // A pass every ms with PTT held (a packet every 10 ms): the key sequence after t_settle,
    // pending over its settle, then keyed.
    let mut seq = 3;
    let mut keyed_at = None;
    for ms in t1 + 1..t1 + 200 {
        if ms % 10 == 0 {
            b.now_us = ms * 1000;
            key.on_high_priority(hp(seq, true), ms, &mut tx, &ctx, &mut b);
            seq += 1;
        }
        pass(&mut key, &mut tx, &mut b, ms);
        if keyed_at.is_none() && key.keyed() == Some(Source::Ptt) {
            keyed_at = Some(ms);
        }
    }
    let keyed_at = keyed_at.expect("keyed within 200 ms");
    assert!(keyed_at >= t1 + 20, "not before t_settle: {keyed_at}");
    let steps: std::vec::Vec<&str> = b.seq.log[before + 1..].iter().map(|s| s.as_str()).collect();
    assert_eq!(steps, ["pins_out", "BiasAndChainA", "TrAndRxAttenuator", "Settle", "Send", "RfDelay", "Rf"]);
    // T-A3-71 (0085): the drive code at the key is the code of the drive P-PWR-1 maps L to: tb's
    // 150 W at 255, L = 100 W (the context's limit), class SSB: drive 170, never above.
    assert_eq!(b.rf_code, Some(keyseq::drive_code(170)), "the cap at the key, not 0 and not 255");

    // PTT released: the unkey, RF off at once, the rest once RF is gone (guard time 30 ms).
    let t2 = t1 + 200;
    b.now_us = t2 * 1000;
    key.on_high_priority(hp(seq, false), t2, &mut tx, &ctx, &mut b);
    assert_eq!(key.keyed(), None);
    for ms in t2 + 1..t2 + 100 {
        pass(&mut key, &mut tx, &mut b, ms);
    }
    assert!(!b.unkey.pending() && !b.unkey.rf_off_owed());
    let tail: std::vec::Vec<&str> = b.seq.log.iter().rev().take(6).rev().map(|s| s.as_str()).collect();
    assert_eq!(tail, ["RfOff", "RfGone", "SendReleased", "TrBiasChainABack", "DeferredApplied", "pins_back"], "{:?}", b.seq.log);
    assert!(b.spi1_frames >= 1);
}

#[test]
fn a_refused_chain_a_frame_keeps_every_key_step_out_with_ptt_held_past_t_settle_a0558f5b_t1() {
    // fw-m2's T1 on a0558f5b: SPI1 refused (its kernel clock mux not as set: spi123_clock_ok),
    // so the relays' chain A frame is not latched. PTT held well past t_settle: the key is
    // refused at the key path (chain A not latched), no key step, no pin out, never keyed.
    let mut b = Board { spi1_refused: true, ..Default::default() };
    let (mut key, mut tx, ctx) = armed(&mut b);
    let t0 = 1000;
    b.now_us = t0 * 1000;
    key.on_high_priority(hp(1, false), t0, &mut tx, &ctx, &mut b);
    let t1 = t0 + 440;
    b.now_us = t1 * 1000;
    key.on_high_priority(hp(2, true), t1, &mut tx, &ctx, &mut b);
    assert_eq!(b.spi1_frames, 1, "the frame was tried");
    assert!(!b.chain_a.may_key());
    let mut seq = 3;
    for ms in t1 + 1..t1 + 300 {
        if ms % 10 == 0 {
            b.now_us = ms * 1000;
            key.on_high_priority(hp(seq, true), ms, &mut tx, &ctx, &mut b);
            seq += 1;
        }
        b.now_us = ms * 1000;
        key.tick(ms, 1000, 60_000, &mut tx, &mut b);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
        assert_eq!(key.keyed(), None, "at {ms} ms");
        assert!(!b.key_run.pending(), "no key sequence under way at {ms} ms");
    }
    assert!(b.seq.log.iter().all(|l| l.starts_with("spi1")), "no key step, no pin out: {:?}", b.seq.log);
    assert_eq!(key.relay_wait(), None, "the waiting edge ended at t_settle, refused (not latched)");
    assert!(tx.keyed().is_none(), "the core holds no transmission");
}

#[test]
fn keyed_with_a_zero_coupler_reading_the_live_forward_power_row_neither_faults_nor_unkeys_7b9b77bd_t_a3_80() {
    // emu's T-A3-80 on 7b9b77bd: the coupler channels unset (forward reading 0), the row live:
    // the image entered fault 19 and unkeyed 22 ms into the key, because the board's samples
    // carried no L and no class. Now they carry the key's: a zero reading is inside every bound.
    use g7250_radio::fwd_window::FwdWindows;
    let mut b = Board::default();
    let (mut key, mut tx, ctx) = armed(&mut b);
    let mut w = FwdWindows::new();
    let t0 = 1000;
    b.now_us = t0 * 1000;
    key.on_high_priority(hp(1, false), t0, &mut tx, &ctx, &mut b);
    let t1 = t0 + 440;
    b.now_us = t1 * 1000;
    key.on_high_priority(hp(2, true), t1, &mut tx, &ctx, &mut b);
    let mut keyed_at = None;
    let mut seq = 3;
    for ms in t1 + 1..t1 + 400 {
        b.now_us = ms * 1000;
        if ms % 10 == 0 {
            key.on_high_priority(hp(seq, true), ms, &mut tx, &ctx, &mut b);
            seq += 1;
        }
        key.tick(ms, 1000, 60_000, &mut tx, &mut b);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
        if key.keyed().is_some() && keyed_at.is_none() {
            keyed_at = Some(ms);
            w.keyed_at(ms);
        }
        // A sensor step every ms: the coupler reads 0 W, the DUC gets the host's I&Q.
        w.fwd(ms, 0);
        if key.keyed().is_some() {
            w.sample(ms, 1_000);
        }
        let s = g7250_safety::limits::Sample { now_ms: ms, fwd_mw: Some(0), rev_mw: Some(0), fwd_window: w.window(ms), ..Default::default() };
        let r = key.on_sample(s, false, &mut tx, &mut b);
        assert_eq!(r.fault, None, "no fault at {ms} ms");
        assert_eq!(r.lower_drive, 0, "no REDUCE at {ms} ms");
        if let Some(k) = keyed_at {
            assert_eq!(key.keyed(), Some(Source::Ptt), "still keyed {} ms after the key", ms - k);
        }
    }
    assert!(keyed_at.is_some(), "keyed");
}
