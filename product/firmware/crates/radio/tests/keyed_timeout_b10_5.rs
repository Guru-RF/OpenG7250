// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! B10.5's keyed timeout under a full DUC stream, as spec f4b990b6 reads it (T-A3-81 (a)): the
//! last acted High Priority packet arrives at a random point of the keyed loop's pass; RF off
//! (the unkey, `TX_STATE` bit 0 clear) comes between `KEYED_TIMEOUT` and `KEYED_TIMEOUT` + 10 ms
//! after its arrival, never before; SEND is released after RF gone: in guard mode between
//! `t_rf_off` and `t_rf_off` + 10 ms after RF off, in threshold mode within 10 ms of the first
//! reading below `P_rf_off`.
//!
//! The firmware under test is the real one: `KeyPath` (the High Priority stamp, the keyed timeout
//! in `tick`, the unkey), `keyseq::UnkeyRun` (RF off at once, RF gone judged at each tick, then
//! SendReleased) and the relays from tb's simulated set with the emulator keying build's P-RF-3
//! (guard, 30 ms), or a threshold P-RF-3 through `calset::relays_with`. The board is
//! tests/emu_keys_ptt.rs's, which does what main.rs's `BoardRf` does with those parts.
//!
//! The time is a model of the keyed net loop at 192 kS/s, in µs, from tests/read_bounds.rs's
//! `Keyed` rig: the pass's parts (tick 15 us, its sends 290 us, tick_key 15 us, tick_limits 470
//! us, twice; the untimed rest in 200 us pieces; then six 1027 entries and two 1029 entries),
//! a check (1027 emptied, two datagrams at most, then 1029 one datagram each) after every part,
//! the keyed status packet every ms, a DUC I&Q datagram every 1.25 ms (read 890 us, handling
//! 110 us, status 50 us: the targets that keep it without a drop), and the safety tick (`tick`)
//! from any check once `SAFETY_TICK_DUE_US` old and at the pass's two tick_limits. The key path
//! sees the clock in whole ms, as `crate::now_ms()` gives it. 1027 holds two datagrams; a third is
//! dropped, and the bound then counts from the last packet the key path acted on.
#![cfg(feature = "emu-keys")]

use g7250_radio::calset;
use g7250_radio::ddc::{CHECK_US, HP_READ_US};
use g7250_radio::session::SAFETY_TICK_DUE_US;
use g7250_safety::keypath::{KeyPath, Keyer, Requests, DSP_CLOCK_HZ};
use g7250_safety::keyseq::{self, ChainALatch, DriveWriter, KeyProgress, KeyRun, KeyStep, SeqActuator, UnkeyRun, UnkeyStep, IN_FORCE};
use g7250_safety::relays::{PathState, Timing};
use g7250_safety::tx::{self, ArmContext, ArmOutcome, KeyContext, KeyPermit, RfActuator, Source, TxCore, MEASURED};

fn chain_a_bits() -> [Option<u8>; g7250_radio::record::TX_BANDS.len()] {
    let mut b = [None; g7250_radio::record::TX_BANDS.len()];
    for (i, x) in b.iter_mut().enumerate() {
        *x = Some(if i < 6 { i as u8 } else { 6 });
    }
    b
}

/// The board's unkey steps with the board's clock at each, µs.
#[derive(Default)]
struct Seq {
    now_us: u64,
    rf_off_us: Option<u64>,
    send_us: Option<u64>,
    /// The unkey's steps in order, with their times, then pins_back (None).
    unkey_log: std::vec::Vec<(Option<UnkeyStep>, u64)>,
    /// The last key sequence's T/R step, µs.
    tr_us: Option<u64>,
}

impl SeqActuator for Seq {
    fn pins_out(&mut self) {}
    fn pins_back(&mut self) {
        self.unkey_log.push((None, self.now_us));
    }
    fn key_step(&mut self, s: KeyStep) -> bool {
        if s == KeyStep::TrAndRxAttenuator {
            self.tr_us = Some(self.now_us);
        }
        true
    }
    fn unkey_step(&mut self, s: UnkeyStep) {
        self.unkey_log.push((Some(s), self.now_us));
        match s {
            UnkeyStep::RfOff => self.rf_off_us = Some(self.now_us),
            UnkeyStep::SendReleased => self.send_us = Some(self.now_us),
            _ => {}
        }
    }
    fn bias_safe(&mut self) {}
}

/// main.rs's `BoardRf` (as tests/emu_keys_ptt.rs), with the forward-power reading the model
/// gives at each tick in threshold mode.
#[derive(Default)]
struct Board {
    seq: Seq,
    now_us: u64,
    key_run: KeyRun,
    unkey: UnkeyRun,
    chain_a: ChainALatch,
    drive: DriveWriter,
    timing: Option<Timing>,
    /// The reading falls below `P_rf_off` this long after RF off (threshold mode); `None`: no
    /// reading given (guard mode).
    decay_us: Option<u64>,
    /// When the first reading below `P_rf_off` was given.
    below_us: Option<u64>,
    /// Each relay frame written (Keyer::relay_state: chain A's frame on the board), µs.
    relay_writes: std::vec::Vec<u64>,
    /// Keyer::key_settles answers false: a key through the relays waits their settle first, as up
    /// to 13777f6f (the tick rule's comparison, gate 394's N1).
    no_key_settle: bool,
}

impl RfActuator for Board {
    fn unkey(&mut self) {
        let tr_at = core::mem::replace(&mut self.key_run, KeyRun::new()).settle_end_us();
        let rf_was_on = self.drive.rf_reached();
        self.drive.at_unkey();
        let t = self.timing;
        self.seq.now_us = self.now_us;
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
            self.seq.now_us = self.now_us;
            self.key_run.start(&IN_FORCE, t.as_ref(), &mut self.seq, self.now_us)
        } else {
            self.key_run.abandon();
            Err(keyseq::KeyStop::FactsPending)
        };
        if out == Ok(KeyProgress::Keyed) {
            let _ = self.drive.before_rf();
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
        self.relay_writes.push(self.now_us);
        if self.chain_a.on_state(state, &chain_a_bits()).is_some() {
            self.chain_a.latched(true);
        }
    }
    fn unkey_poll(&mut self, now_ms: u64, fwd_mw: Option<u32>) {
        // Threshold mode: the reading of this tick, above P_rf_off until the decay after RF off.
        let fwd = match (self.decay_us, self.seq.rf_off_us) {
            (Some(d), Some(off)) if self.now_us >= off + d => {
                self.below_us.get_or_insert(self.now_us);
                Some(0)
            }
            (Some(_), _) => Some(P_RF_OFF_MW * 2),
            (None, _) => fwd_mw,
        };
        self.seq.now_us = self.now_us;
        // In µs, as main.rs's BoardRf (T-A3-76): RF gone by the guard at t_rf_off.
        let _ = now_ms;
        let _ = self.unkey.poll(&mut self.seq, self.now_us, fwd);
    }
    fn unkey_pending(&self) -> bool {
        self.unkey.pending()
    }
    fn key_settles(&self) -> bool {
        !self.no_key_settle
    }
    fn key_timing(&mut self, timing: Option<Timing>) {
        self.timing = timing;
    }
    fn drive_level(&mut self, level: u8) {
        let _ = self.drive.set(level);
    }
}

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

/// tb's simulated set (tests/emu_keys_ptt.rs `tb_set`).
fn tb_set() -> std::vec::Vec<u8> {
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

const HZ: u64 = 14_200_000;
/// The threshold mode's P_rf_off, mW, and its t_rf_off (used only without a reading), µs.
const P_RF_OFF_MW: u32 = 500;
const T_RF_OFF_US: u32 = 30_000;
/// The emulator keying build's guard time (calset values::simulated::P_RF_3).
const GUARD_US: u64 = 30_000;

fn phase(hz: u64) -> u32 {
    (hz << 32).div_ceil(DSP_CLOCK_HZ) as u32
}

/// PTT held, DUC0 at 14.2 MHz, drive 255; sequence number 0 as tb's bench sends (unnumbered).
fn hp() -> Requests {
    Requests { ptt: true, duc0: Some(phase(HZ)), seq: 0, drive: Some(255), ..Default::default() }
}

/// RF gone by threshold (P-RF-3 mode 0) or the build's guard (mode 1, 30 ms).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Guard,
    Threshold { decay_us: u64 },
}

/// Keyed with tb's set and the arm, as the emu-keys image after SET_CALIBRATION, the arm and a
/// PTT edge: a pass every ms until keyed. Returns the key path, the TX core, the context, the
/// board and the ms keyed.
fn keyed(mode: Mode) -> (KeyPath, TxCore, KeyContext, Board) {
    keyed_with(mode, None)
}

/// [`keyed`], with a DUC-specific packet taken before the key (`duc`: the CW settings).
fn keyed_with(mode: Mode, duc: Option<[u8; 60]>) -> (KeyPath, TxCore, KeyContext, Board) {
    keyed_from(&tb_set(), mode, duc)
}

/// [`keyed_with`] from a given stored set.
fn keyed_from(stored: &[u8], mode: Mode, duc: Option<[u8; 60]>) -> (KeyPath, TxCore, KeyContext, Board) {
    let stored = stored.to_vec();
    let mut b = Board::default();
    let mut tx = TxCore::new(1, &MEASURED);
    assert!(tx.set_measured(&calset::measured_of_set(&stored)));
    let relays = match mode {
        Mode::Guard => calset::relays_of_set(&stored),
        Mode::Threshold { decay_us } => {
            b.decay_us = Some(decay_us);
            let mut p3 = std::vec![0u8];
            p3.extend_from_slice(&P_RF_OFF_MW.to_be_bytes());
            p3.extend_from_slice(&T_RF_OFF_US.to_be_bytes());
            calset::relays_with(&stored, Some(&p3))
        }
    }
    .expect("relays from the set's P-RF-2 and P-RF-3");
    let mut key = KeyPath::new();
    if let Some(p) = duc {
        key.on_duc_specific(&p);
    }
    key.set_closed_bands(0);
    key.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
    key.set_relays(Some(relays));
    key.set_drive_maps(calset::drive_maps_of_set(&stored));
    key.limits.set_fwd(calset::fwd_limits_of_set(&stored));
    key.pa_enable(true, &mut tx, &mut b);
    let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
    let v = tx.token() ^ tx::ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm, &mut b), ArmOutcome::Armed);
    let ctx = KeyContext { freq_in_range: key.state_of(HZ).is_some(), pa_enabled: true, mode_class_declared: true, limit_mw: 100_000, class: Some(g7250_safety::limits::ModeClass::Ssb), ..Default::default() };
    let t0 = 1000;
    b.now_us = t0 * 1000;
    key.on_high_priority(hp(), t0, &mut tx, &ctx, &mut b);
    for ms in t0 + 1..t0 + 200 {
        b.now_us = ms * 1000;
        if ms % 10 == 0 {
            key.on_high_priority(hp(), ms, &mut tx, &ctx, &mut b);
        }
        key.tick(ms, 500, 60_000, &mut tx, &mut b);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
    }
    assert_eq!(key.keyed(), Some(Source::Ptt), "keyed after t_settle");
    (key, tx, ctx, b)
}

/// The keyed loop's time (read_bounds.rs `Keyed`), driving the key path.
struct Loop {
    key: KeyPath,
    tx: TxCore,
    ctx: KeyContext,
    b: Board,
    timeout_ms: u32,
    t: u64,
    /// 1027: arrivals not yet in the socket, the socket (two places), the last acted packet's
    /// arrival, the drops.
    hp: std::collections::VecDeque<u64>,
    held: std::collections::VecDeque<u64>,
    last_acted: Option<u64>,
    hp_dropped: u32,
    /// 1029: the next arrival (every 1250 us) and the datagrams held.
    duc_next: u64,
    duc_held: u32,
    status_at: u64,
    safety_at: u64,
}

impl Loop {
    fn work(&mut self, us: u64) {
        self.t += us;
        while self.hp.front().is_some_and(|&a| a <= self.t) {
            let a = self.hp.pop_front().unwrap();
            if self.held.len() >= 2 {
                self.hp_dropped += 1;
            } else {
                self.held.push_back(a);
            }
        }
        while self.duc_next <= self.t {
            self.duc_held = (self.duc_held + 1).min(2);
            self.duc_next += 1250;
        }
    }
    /// The safety tick (P2::tick_key, the key path's tick at this ms; then tick_limits).
    fn safety(&mut self) {
        let elapsed = self.t - self.safety_at;
        self.work(15);
        self.b.now_us = self.t;
        let ms = self.t / 1000;
        self.key.tick(ms, self.timeout_ms, 60_000, &mut self.tx, &mut self.b);
        self.key.poll_relays(ms, &mut self.tx, &self.ctx, &mut self.b);
        self.work(CHECK_US);
        self.work(100 + 40 * elapsed / 1000);
        self.work(CHECK_US);
        self.safety_at = self.t;
    }
    fn status(&mut self) {
        if self.t >= self.status_at {
            self.work(50);
            self.status_at += 1000;
        }
    }
    /// 1027 emptied (two datagrams at most), each acted on at the read's ms.
    fn read_1027(&mut self) {
        self.work(CHECK_US);
        let mut n = 0;
        while n < 2 {
            let Some(a) = self.held.pop_front() else { break };
            self.work(HP_READ_US);
            self.b.now_us = self.t;
            self.key.on_high_priority(hp(), self.t / 1000, &mut self.tx, &self.ctx, &mut self.b);
            self.last_acted = Some(a);
            n += 1;
        }
    }
    /// A check: the safety tick when due, 1027, then 1029 up to `max` datagrams with 1027 after each.
    fn check(&mut self, max: u32) {
        if self.t - self.safety_at >= SAFETY_TICK_DUE_US {
            self.safety();
        }
        self.read_1027();
        let mut n = 0;
        while self.duc_held > 0 && n < max {
            self.status();
            self.duc_held -= 1;
            self.work(890 + 110);
            self.read_1027();
            n += 1;
        }
    }
    fn pass(&mut self) {
        let parts = [15, 290, 15, 470, 15, 290, 15, 470, 200, 200, 200, 200, 200, 200, 200, 200];
        for (i, p) in parts.into_iter().enumerate() {
            self.status();
            if i == 3 || i == 7 {
                self.safety();
            } else {
                self.work(p);
            }
            self.check(2);
        }
        for _ in 0..6 {
            self.status();
            self.check(2);
            self.work(50);
        }
        for _ in 0..2 {
            self.status();
            self.check(1);
        }
    }
}

/// One trial: keyed, High Priority packets every `period_us` from `start_us` after the key to the
/// last one at `start_us + 300 ms` (the stop), then nothing on 1027. Returns (the last acted
/// packet's arrival, RF off, SEND released, the first reading below P_rf_off, 1027 drops), µs.
fn trial(mode: Mode, timeout_ms: u32, period_us: u64, start_us: u64) -> (u64, u64, u64, Option<u64>, u32) {
    let (key, tx, ctx, b) = keyed(mode);
    let t0 = b.now_us + 1000;
    let stop = t0 + start_us + 300_000;
    let hp: std::collections::VecDeque<u64> = (0..).map(|k| t0 + start_us + k * period_us).take_while(|&a| a <= stop).collect();
    let mut l = Loop { key, tx, ctx, b, timeout_ms, t: t0, hp, held: Default::default(), last_acted: None, hp_dropped: 0, duc_next: t0, duc_held: 0, status_at: t0, safety_at: t0 };
    let end = stop + timeout_ms as u64 * 1000 + 200_000;
    while l.t < end && l.b.seq.send_us.is_none() {
        l.pass();
    }
    let last = l.last_acted.expect("a packet acted on");
    let rf_off = l.b.seq.rf_off_us.expect("RF off");
    let send = l.b.seq.send_us.expect("SEND released");
    assert_eq!(l.key.keyed(), None);
    (last, rf_off, send, l.b.below_us, l.hp_dropped)
}

/// The High Priority periods: tb's median and longest spacing in emu's T-A3-81 (a) split
/// (4.61 ms, 24.87 ms), and 10 ms between.
const PERIODS_US: [u64; 3] = [4_610, 10_000, 24_870];

fn starts(period_us: u64) -> impl Iterator<Item = u64> {
    // The last packet's arrival at points spread over a pass and a period.
    (0..period_us.max(6_000)).step_by(173)
}

#[test]
fn rf_off_between_keyed_timeout_and_10_ms_after_the_last_acted_packet_never_before_send_after_the_guard_b10_5_f4b990b6() {
    let mut worst = (u64::MAX, 0u64, u64::MAX, 0u64);
    let mut n = 0;
    for timeout_ms in [100u32, 500] {
        let t = timeout_ms as u64 * 1000;
        for period in PERIODS_US {
            for start in starts(period).step_by(3) {
                let (last, rf_off, send, _, _) = trial(Mode::Guard, timeout_ms, period, start);
                let after = rf_off - last;
                assert!(after >= t, "{timeout_ms} ms, period {period}, start {start}: RF off {after} us after the last acted packet, not before KEYED_TIMEOUT");
                assert!(after <= t + 10_000, "{timeout_ms} ms, period {period}, start {start}: RF off {after} us after the last acted packet, within KEYED_TIMEOUT + 10 ms");
                let send_after = send - rf_off;
                assert!((GUARD_US..=GUARD_US + 10_000).contains(&send_after), "{timeout_ms} ms, period {period}, start {start}: SEND {send_after} us after RF off, between t_rf_off and t_rf_off + 10 ms");
                worst = (worst.0.min(after - t), worst.1.max(after - t), worst.2.min(send_after), worst.3.max(send_after));
                n += 1;
            }
        }
    }
    assert!(n > 100, "{n} trials");
    std::println!("{n} trials: RF off KEYED_TIMEOUT + {} to + {} us after the last acted packet; SEND {} to {} us after RF off", worst.0, worst.1, worst.2, worst.3);
}

#[test]
fn in_threshold_mode_send_follows_the_first_reading_below_p_rf_off_within_10_ms_b10_5_f4b990b6() {
    let mut worst = 0u64;
    let mut n = 0;
    for timeout_ms in [100u32, 500] {
        let t = timeout_ms as u64 * 1000;
        for period in PERIODS_US {
            for start in starts(period).step_by(7) {
                for decay_us in [0u64, 3_000, 17_000, 29_000] {
                    let (last, rf_off, send, below, _) = trial(Mode::Threshold { decay_us }, timeout_ms, period, start);
                    let after = rf_off - last;
                    assert!(after >= t && after <= t + 10_000, "{timeout_ms} ms, period {period}, start {start}: RF off {after} us after the last acted packet");
                    let below = below.expect("a reading below P_rf_off");
                    assert!(below >= rf_off + decay_us, "the model's reading");
                    assert!(send >= below && send - below <= 10_000, "{timeout_ms} ms, period {period}, start {start}, decay {decay_us}: SEND {} us after the first reading below P_rf_off", send as i64 - below as i64);
                    worst = worst.max(send - below);
                    n += 1;
                }
            }
        }
    }
    assert!(n > 100, "{n} trials");
    std::println!("{n} trials: SEND at most {worst} us after the first reading below P_rf_off");
}

/// T-A3-76 on f3857a77 (emu's n4 rows): a keyed retune to another TX state, the release packet
/// carrying the new DUC0 (the unkey, reason 6) and the press 0.3 ms after it (the new edge). The
/// edge waits for the relays (A3.9a item 3): they move once the unkey has released SEND, at RF
/// gone (t_rf_off, 30 ms, after the unkey), and settle for t_settle. With the safety tick only
/// every 2 ms from a check, RF gone was judged up to a tick late and the settle ended past the
/// bound of t_rf_off + t_settle from the edge: refused at some phases of the tick. With the tick
/// due at the unkey's RF-gone time too (session::safety_tick_due, keyseq::UnkeyRun::gone_due_us),
/// the relays move at RF gone and the edge keys at every phase, within the bound and a tick.
/// The guard mode's case (P-RF-3 mode 1, the emulator keying build's 30 ms): in the threshold
/// build (feature prf3-mode0) RF gone comes from a reading below P_rf_off at a tick, not from the
/// time, so this rig without readings does not apply there.
#[cfg(not(feature = "prf3-mode0"))]
#[test]
fn a_keyed_retune_s_new_edge_keys_at_every_tick_phase_with_the_tick_due_at_rf_gone_t_a3_76() {
    use g7250_radio::session::{safety_tick_due, SAFETY_TICK_DUE_US};
    use g7250_safety::relays::T_STEP_US;
    const HZ2: u64 = 7_100_000;
    // A3.9a item 3's bound for this edge (0153 (a)): t_rf_off + t_step + t_settle from the later
    // of the edge and the unkey (the edge, 0.3 ms after it), 30 + 1 + 20 ms.
    const BOUND_US: u64 = 50_000 + T_STEP_US;
    // One trial: the unkey at `t_u` µs, the tick's phase `phase` µs; `fix`: the tick due at RF
    // gone too. Returns when the relays let the key go on after the edge (the wait's end, the key
    // sequence then under way), µs, or None (refused at the bound).
    let trial = |tick_phase: u64, frac: u64, fix: bool| -> Option<u64> {
        let (mut key, mut tx, ctx, mut b) = keyed(Mode::Guard);
        // The relays' wait as up to 13777f6f (their settle before the key), so that the wait's end
        // shows whether RF gone was judged at t_rf_off (gate 394's N1).
        b.no_key_settle = true;
        assert_ne!(key.state_of(HZ), key.state_of(HZ2), "another TX state");
        let t_u = b.now_us + 20_000 + frac;
        let edge = t_u + 300;
        let ctx2 = KeyContext { freq_in_range: key.state_of(HZ2).is_some(), ..ctx };
        let mut last = t_u - tick_phase;
        let mut released = false;
        let mut pressed = false;
        let mut t = t_u;
        while t < edge + 80_000 {
            if !released {
                b.now_us = t;
                let r = Requests { ptt: false, duc0: Some(phase(HZ2)), ..hp() };
                key.on_high_priority(r, t / 1000, &mut tx, &ctx2, &mut b);
                assert_eq!(key.keyed(), None, "the retune unkeys");
                released = true;
            }
            if !pressed && t >= edge {
                b.now_us = t;
                let r = Requests { ptt: true, duc0: Some(phase(HZ2)), ..hp() };
                key.on_high_priority(r, t / 1000, &mut tx, &ctx2, &mut b);
                pressed = true;
            }
            let gone = if fix { b.unkey.gone_due_us() } else { None };
            let due = if fix { safety_tick_due(t, last, gone) } else { t.saturating_sub(last) >= SAFETY_TICK_DUE_US };
            if pressed && due {
                b.now_us = t;
                key.tick(t / 1000, 500, 60_000, &mut tx, &mut b);
                key.poll_relays(t / 1000, &mut tx, &ctx2, &mut b);
                last = t;
                // The relays' wait ends: the key sequence under way (item 3's Key), or refused.
                if key.relay_wait().is_none() {
                    return key.keyed_or_keying().then(|| t - edge);
                }
            } else if due {
                last = t;
            }
            // A check every 100 µs (the loop's stretch between checks).
            t += 100;
        }
        None
    };
    let (mut refused_before, mut worst, mut worst_before) = (0, 0, 0);
    for frac in [0, 250, 500, 750, 950] {
        for ph in (0..SAFETY_TICK_DUE_US).step_by(100) {
            let got = trial(ph, frac, true);
            let us = got.unwrap_or_else(|| panic!("frac {frac}, phase {ph}: refused with the tick due at RF gone"));
            // Within item 3's bound, t_rf_off + t_step + t_settle (gate 441 F1): with the rule the
            // lag of RF gone's judgement is at most t_step (A3.10), never a tick period.
            assert!(us <= BOUND_US, "frac {frac}, phase {ph}: the wait ended {us} us after the edge, over {BOUND_US}");
            worst = worst.max(us);
            match trial(ph, frac, false) {
                Some(b) => worst_before = worst_before.max(b),
                None => refused_before += 1,
            }
        }
    }
    // With the relays' settle before the key (key_settles false), the rule decides how late RF
    // gone is judged after t_rf_off. Up to 0153 the bound had no room for that lag, and without
    // the rule some phases were refused at it (emu on f3857a77). 0153 (a) puts t_step (1 ms) in
    // the bound of an edge that waits on an unkey, and makes the lag at most t_step a duty
    // (A3.10): with the rule every phase ends within the bound (49.7 ms on 9c7c45fe), and
    // without it the lag is up to a tick period, past the bound (51.6 ms on 9c7c45fe; the
    // bound's t_step now leaves room for the wait, so none is refused): the rule matters.
    assert!(worst <= BOUND_US, "with the rule within the bound: {worst} us");
    assert!(refused_before > 0 || worst_before > BOUND_US, "without the rule the wait ends past the bound ({worst_before} against {BOUND_US} us) or is refused");
    println!("T-A3-76: the wait ends at most {worst} us after the edge; without the rule {worst_before} us, {refused_before} of 100 refused");
}

/// Gate (T-A3-81's order question; spec 3f96443e, 3ebdd170): every unkey entry of the key path
/// and the TX core returns the RF path through the one unkey sequence: RF off at the decision,
/// RF gone t_rf_off later, SEND released, then the T/R step (keyseq ALL_BACK: the T/R lines, PF6,
/// PC7 and PH11 among them, and only then PA10; then main.rs writes the bias zeros and chain A
/// 0x10, gate 303's check), then the deferred changes and pins_back. Entries: the keyed timeout,
/// a limit (the maximum TX time), Table A3-2's SWR UNKEY, the CWX cap, the release, a keyed
/// retune, PA disabled, and the arm's drop for each cause (host disarm, watchdog, fault, session
/// change and end, maintenance, link down) (gate 385's N1). The ATU's tune cycle needs a TX
/// calibration this rig does not hold (NotCalibrated): its ends go through the same unkey
/// (reason 11) and unkey_limit (its tune time, as the maximum TX time's), as keypath's own ATU
/// tests show.
/// The stall backstop moves PB14 alone (backstop.rs, pinned by
/// the_keyed_stall_backstop_uses_atomic_stamps_and_only_pb14_and_the_stop_0147).
#[test]
fn every_unkey_entry_returns_the_rf_path_through_the_one_unkey_sequence_send_before_pa10_before_chain_a() {
    use g7250_safety::keyseq::{safe_level_writes, UNKEY_ORDER};
    use g7250_safety::safe_state::{CHAIN_A_OE, TR_LINES};
    // The T/R step's pins: every T/R line before PA10, PA10 its last write.
    let w: std::vec::Vec<_> = safe_level_writes(UnkeyStep::TrBiasChainABack).map(|(p, n, _)| (p, n)).collect();
    let oe = w.iter().position(|&x| x == CHAIN_A_OE).expect("PA10 in the T/R step");
    assert_eq!(oe, w.len() - 1);
    for t in TR_LINES {
        assert!(w.iter().position(|&x| x == t).unwrap() < oe, "{t:?} before PA10");
    }
    // An entry acts once at its start (`first`), or every ms from it on.
    type Entry = fn(&mut KeyPath, &mut TxCore, &KeyContext, &mut Board, u64, bool);
    let entries: [(&str, Entry); 14] = [
        ("keyed timeout", |_, _, _, _, _, _| {}),
        ("maximum TX time", |_, _, _, _, _, _| {}),
        ("release", |k, tx, c, b, ms, first| {
            if !first {
                return;
            }
            k.on_high_priority(Requests { ptt: false, ..hp() }, ms, tx, c, b);
        }),
        ("keyed retune", |k, tx, c, b, ms, first| {
            if !first {
                return;
            }
            k.on_high_priority(Requests { ptt: false, duc0: Some(phase(7_100_000)), ..hp() }, ms, tx, c, b);
        }),
        ("PA disabled", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            k.pa_enable(false, tx, b);
        }),
        ("host disarm", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::HostDisarm, b);
            k.arm_dropped();
        }),
        ("watchdog", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::Watchdog, b);
            k.arm_dropped();
        }),
        ("fault", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::Fault, b);
            k.arm_dropped();
        }),
        ("session change", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::SessionChanged, b);
            k.arm_dropped();
        }),
        ("session end", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::RunCleared, b);
            k.arm_dropped();
            k.session_end();
        }),
        ("maintenance", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::Maintenance, b);
            k.arm_dropped();
        }),
        ("link down", |k, tx, _, b, _, first| {
            if !first {
                return;
            }
            tx.drop(tx::DropReason::LinkDown, b);
            k.arm_dropped();
        }),
        // Table A3-2's SWR UNKEY (reflected power far above S2; T-A3-81 (b)'s path), a sample
        // every ms from the entry on.
        ("SWR UNKEY", |k, tx, _, b, ms, first| {
            if first {
                use g7250_safety::limits::{SwrLimits, Thresholds};
                let swr = SwrLimits { s1_x1000: 2_000, s2_x1000: 3_000, p_min_mw: 1_000, p_swr_mw: 20_000 };
                k.limits.set_thresholds(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
            }
            // After the unkey the coupler reads 0 (RF gone by a reading in the threshold build).
            let (f, r) = if k.keyed().is_some() { (10_000, 9_000) } else { (0, 0) };
            let s = g7250_safety::limits::Sample { now_ms: ms, keyed: true, fwd_mw: Some(f), rev_mw: Some(r), tx_calibrated: true, fwd_limit_mw: 100_000, rf_commanded: true, ..Default::default() };
            k.on_sample(s, false, tx, b);
        }),
        // The CWX cap: PTT with CW selected (break-in clear), a paddle held past CWX_CAP_MS.
        ("CWX cap", |k, tx, c, b, ms, _| {
            if ms % 10 == 0 {
                k.on_high_priority(Requests { dot: true, ..hp() }, ms, tx, c, b);
            }
        }),
    ];
    for (name, entry) in entries {
        let cw = (name == "CWX cap").then(|| {
            let mut p = [0u8; 60];
            p[5] = 0x02; // CW selected, break-in clear (B10.5b item 2)
            p[9] = 20;
            p
        });
        let (mut key, mut tx, ctx, mut b) = keyed_with(Mode::Guard, cw);
        let t0 = b.now_us / 1000 + 1;
        b.seq.unkey_log.clear();
        // The maximum TX time 20 ms for its own entry, else 60 s; packets every 10 ms except for
        // the keyed timeout's entry.
        let max_tx = if name == "maximum TX time" { 20 } else { 60_000 };
        for ms in t0..t0 + 1_500 {
            b.now_us = ms * 1000;
            if ms >= t0 + 5 {
                entry(&mut key, &mut tx, &ctx, &mut b, ms, ms == t0 + 5);
            }
            if !matches!(name, "keyed timeout" | "CWX cap") && ms % 10 == 0 && key.keyed().is_some() {
                key.on_high_priority(hp(), ms, &mut tx, &ctx, &mut b);
            }
            key.tick(ms, 500, max_tx, &mut tx, &mut b);
            key.poll_relays(ms, &mut tx, &ctx, &mut b);
        }
        assert_eq!(key.keyed(), None, "{name}: unkeyed");
        let steps: std::vec::Vec<_> = b.seq.unkey_log.iter().map(|e| e.0).collect();
        let mut want: std::vec::Vec<_> = UNKEY_ORDER.iter().map(|&s| Some(s)).collect();
        want.push(None);
        assert_eq!(steps, want, "{name}: the one unkey sequence, in order, once");
        let at = |s: UnkeyStep| b.seq.unkey_log.iter().find(|e| e.0 == Some(s)).unwrap().1;
        // In the guard build RF is gone t_rf_off after RF off; in the threshold build at the first
        // reading below P_rf_off (here the coupler's 0 at once after the SWR UNKEY).
        if !cfg!(feature = "prf3-mode0") {
            assert!(at(UnkeyStep::TrBiasChainABack) >= at(UnkeyStep::RfOff) + 30_000, "{name}: the T/R step after RF gone (t_rf_off)");
        }
        assert!(at(UnkeyStep::RfGone) <= at(UnkeyStep::TrBiasChainABack), "{name}: the T/R step after RF gone");
        assert!(at(UnkeyStep::SendReleased) <= at(UnkeyStep::TrBiasChainABack), "{name}: SEND released before the T/R step");
    }
}

/// Spec on T-A3-76 at 07d02618 (A3.9a items 2, 3 and 3a): on a keyed retune to another band the
/// new edge keys one t_settle after the last relay command, not two: after RF gone and SEND
/// released the band relays are commanded and the key sequence starts at once (bias and chain A,
/// then the T/R relay and the RX attenuator), and its settle step covers both. Edge to the key
/// (RF, the sequence's last step) is about t_rf_off + t_settle and a pass, here about 50 ms, not
/// t_rf_off + 2 t_settle (about 70 ms, emu's 85 short cycles).
#[cfg(not(feature = "prf3-mode0"))]
#[test]
fn a_keyed_retune_keys_one_t_settle_after_the_relays_command_not_two_t_a3_76() {
    use g7250_radio::session::safety_tick_due;
    let (mut key, mut tx, ctx, mut b) = keyed(Mode::Guard);
    let timing = b.timing.expect("the relays' timing");
    let (t_rf_off, t_settle) = (timing.t_rf_off_us(), timing.t_settle_us as u64);
    let ctx2 = KeyContext { freq_in_range: key.state_of(7_100_000).is_some(), ..ctx };
    let t_u = b.now_us + 20_000;
    let edge = t_u + 300;
    b.now_us = t_u;
    key.on_high_priority(Requests { ptt: false, duc0: Some(phase(7_100_000)), ..hp() }, t_u / 1000, &mut tx, &ctx2, &mut b);
    assert_eq!(key.keyed(), None, "the retune unkeys");
    let mut last = t_u;
    let mut t = edge;
    b.now_us = t;
    key.on_high_priority(Requests { ptt: true, duc0: Some(phase(7_100_000)), ..hp() }, t / 1000, &mut tx, &ctx2, &mut b);
    let mut keyed_at = None;
    while t < edge + 120_000 {
        if safety_tick_due(t, last, b.unkey.gone_due_us()) {
            b.now_us = t;
            key.tick(t / 1000, 500, 60_000, &mut tx, &mut b);
            key.poll_relays(t / 1000, &mut tx, &ctx2, &mut b);
            last = t;
            if key.keyed() == Some(Source::Ptt) {
                keyed_at = Some(t);
                break;
            }
        }
        if t % 10_000 < 100 {
            b.now_us = t;
            key.on_high_priority(Requests { ptt: true, duc0: Some(phase(7_100_000)), ..hp() }, t / 1000, &mut tx, &ctx2, &mut b);
        }
        t += 100;
    }
    let us = keyed_at.expect("keyed") - edge;
    // One settle: t_rf_off + t_settle and up to two passes (the 2 ms tick) and the ms clock.
    assert!(us <= t_rf_off + t_settle + 2 * 2_000 + 1_000, "keyed {us} us after the edge (t_rf_off {t_rf_off}, t_settle {t_settle})");
    assert!(us + 1_000 >= t_rf_off + t_settle - 300, "not before one settle: {us} us");
}

/// emu's unkey 399 of T-A3-81 on f3857a77 (gate's (h1) to (h3)): while the board's unkey waits
/// for RF gone (after RF off, before SEND and the T/R step), no entry of the key path writes a
/// relay frame (chain A's): a session end, a takeover's drop, new relays from a calibration, a
/// retune, a receive-frequency change, a tick and a relay poll. What changed goes after the T/R
/// step. Before, a session end in the wait re-sent the relays' TX frame with bit 7 clear (0x90
/// to 0x10) under RF.
#[test]
fn no_relay_frame_is_written_while_the_unkey_waits_for_rf_gone_t_a3_81_unkey_399() {
    use g7250_safety::keyseq::UNKEY_ORDER;
    let (mut key, mut tx, ctx, mut b) = keyed(Mode::Guard);
    let t0 = b.now_us / 1000 + 1;
    b.relay_writes.clear();
    b.seq.unkey_log.clear();
    b.now_us = t0 * 1000;
    // The drop of a session end: RF off now, RF gone t_rf_off later.
    tx.drop(tx::DropReason::RunCleared, &mut b);
    key.arm_dropped();
    assert!(b.unkey.pending(), "the unkey waits for RF gone");
    let stored = tb_set();
    for ms in t0 + 1..t0 + 28 {
        b.now_us = ms * 1000;
        match ms - t0 {
            1 => key.session_end(),
            3 => key.set_relays(calset::relays_of_set(&stored)),
            5 => {
                key.on_high_priority(Requests { ptt: false, duc0: Some(phase(7_100_000)), ..hp() }, ms, &mut tx, &ctx, &mut b);
            }
            7 => key.rx_state_changed(PathState::Rx(1), ms, &mut b),
            _ => {}
        }
        key.tick(ms, 500, 60_000, &mut tx, &mut b);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
        assert!(b.unkey.pending(), "still waiting at {ms} ms");
        assert!(b.relay_writes.is_empty(), "no relay frame while the unkey waits ({:?} at {ms} ms)", b.relay_writes);
    }
    // Then RF gone, SEND, the T/R step; the relays' frame only after it.
    for ms in t0 + 28..t0 + 80 {
        b.now_us = ms * 1000;
        key.tick(ms, 500, 60_000, &mut tx, &mut b);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
    }
    assert!(!b.unkey.pending());
    let steps: std::vec::Vec<_> = b.seq.unkey_log.iter().map(|e| e.0).collect();
    assert_eq!(&steps[..UNKEY_ORDER.len()], &UNKEY_ORDER.map(Some)[..]);
    let tr = b.seq.unkey_log.iter().find(|e| e.0 == Some(UnkeyStep::TrBiasChainABack)).unwrap().1;
    assert!(b.relay_writes.iter().all(|&w| w >= tr), "relay frames only after the T/R step: {:?}, T/R at {tr}", b.relay_writes);
}

/// Gate's (i1) to (i3) on 660a2a4e and dedd9601 (T-A1-35, T-A3-13, T-B10-13, -43, -45, T-B11-13,
/// T-B5-13, T-A3-81's last trial): every session end while keyed goes through the board's one
/// end step, regmap::end_session (p2.rs: a session's own end by run 0, stop, watchdog, link or
/// takeover; an update's MAINTENANCE; an address change's SESSION_CHANGED), which drops the arm
/// (the unkey: RF off now) and ends the key path's session. Through every one of them no relay
/// frame (chain A's, with its T/R bit 7) is written until the unkey's T/R step after RF gone.
/// Before 306f8e5d's guard the key path's session end re-sent the relays' TX frame with bit 7
/// clear 0.3 to 1.4 ms after RF off.
#[test]
fn every_keyed_session_end_writes_no_relay_frame_before_the_unkey_s_t_r_step_i1_i3() {
    use g7250_radio::regmap::{end_session, EndDrop, RegMap};
    let ends: [(&str, EndDrop); 7] = [
        ("run 0", EndDrop::Reason(tx::DropReason::RunCleared)),
        ("watchdog", EndDrop::Reason(tx::DropReason::Watchdog)),
        ("link down", EndDrop::Reason(tx::DropReason::LinkDown)),
        ("rediscovery", EndDrop::Reason(tx::DropReason::Rediscovery)),
        ("maintenance", EndDrop::Reason(tx::DropReason::Maintenance)),
        ("session changed", EndDrop::Reason(tx::DropReason::SessionChanged)),
        ("takeover", EndDrop::Takeover),
    ];
    for (name, end) in ends {
        let (mut key, mut tx, ctx, mut b) = keyed(Mode::Guard);
        let mut regs = RegMap::new([0; g7250_radio::record::LEN]);
        let t0 = b.now_us / 1000 + 1;
        b.relay_writes.clear();
        b.seq.unkey_log.clear();
        b.now_us = t0 * 1000;
        end_session(&mut regs, &mut tx, &mut key, end, &mut b);
        assert!(b.unkey.pending(), "{name}: the unkey waits for RF gone");
        for ms in t0 + 1..t0 + 80 {
            b.now_us = ms * 1000;
            key.tick(ms, 500, 60_000, &mut tx, &mut b);
            key.poll_relays(ms, &mut tx, &ctx, &mut b);
        }
        assert!(!b.unkey.pending(), "{name}: RF gone, the unkey ended");
        let tr = b.seq.unkey_log.iter().find(|e| e.0 == Some(UnkeyStep::TrBiasChainABack)).unwrap_or_else(|| panic!("{name}: the T/R step")).1;
        assert!(b.relay_writes.iter().all(|&w| w >= tr), "{name}: relay frames only after the T/R step: {:?}, T/R at {tr}", b.relay_writes);
    }
}

/// Gate's j3 on 07d02618's T-A3-81 (a): with the safety tick also due at the keyed timeout's own
/// time (session::keyed_timeout_due_us), the timeout's unkey (RF off) comes within one check's
/// stretch of the first whole ms past KEYED_TIMEOUT from the last acted packet, at every phase of
/// the 2 ms tick; without it up to a tick period later.
#[test]
fn the_keyed_timeout_acts_at_its_own_time_at_every_tick_phase_j3() {
    use g7250_radio::session::{keyed_timeout_due_us, safety_tick_due, SAFETY_TICK_DUE_US};
    let kt = 500u32;
    let run = |phase: u64, frac: u64, rule: bool| -> u64 {
        let (mut key, mut tx, ctx, mut b) = keyed(Mode::Guard);
        let t_hp = b.now_us + 20_000 + frac;
        b.now_us = t_hp;
        key.on_high_priority(hp(), t_hp / 1000, &mut tx, &ctx, &mut b);
        b.seq.rf_off_us = None;
        let mut last = t_hp - phase;
        let mut t = t_hp;
        while b.seq.rf_off_us.is_none() && t < t_hp + 1_000_000 {
            let due = if rule { keyed_timeout_due_us(key.keyed_or_keying(), key.last_hp_ms(), kt) } else { None };
            if safety_tick_due(t, last, due) {
                b.now_us = t;
                key.tick(t / 1000, kt, 60_000, &mut tx, &mut b);
                last = t;
            }
            t += 100;
        }
        b.seq.rf_off_us.expect("RF off") - t_hp
    };
    let (mut worst_rule, mut worst_old) = (0, 0);
    for frac in [0, 300, 700, 999] {
        for phase in (0..SAFETY_TICK_DUE_US).step_by(100) {
            let with = run(phase, frac, true);
            // Not before KEYED_TIMEOUT; within the ms rounding (1 ms) and one check (0.1 ms).
            assert!(with >= kt as u64 * 1000, "frac {frac}, phase {phase}: RF off {with} us, before the timeout");
            assert!(with <= kt as u64 * 1000 + 1_000 + 100, "frac {frac}, phase {phase}: RF off {with} us after the last packet");
            worst_rule = worst_rule.max(with);
            worst_old = worst_old.max(run(phase, frac, false));
        }
    }
    assert!(worst_old > worst_rule + 500, "the 2 ms tick alone acts later: {worst_old} against {worst_rule} us");
}


// The tests below run on the build's P-RF-3: the guard (mode 1), or in the threshold-mode keying
// build (prf3-mode0) mode 0, where RF gone comes from a reading below P_rf_off. There the board's
// unkey sequence gets it from the model (Mode::Threshold's decay) and the key path's relays from
// a sample of the coupler reading 0 at every pass while unkeyed (`coupler_quiet`).
const MODE: Mode = if cfg!(feature = "prf3-mode0") { Mode::Threshold { decay_us: 5_000 } } else { Mode::Guard };

/// The coupler reads 0 while nothing is keyed or keying (RF gone by a reading in mode 0): the
/// key path's relays judge RF gone from it (KeyPath::on_sample's last forward reading).
fn coupler_quiet(key: &mut KeyPath, tx: &mut TxCore, b: &mut Board, ms: u64) {
    if key.keyed().is_none() {
        let s = g7250_safety::limits::Sample { now_ms: ms, keyed: false, fwd_mw: Some(0), rev_mw: Some(0), tx_calibrated: true, ..Default::default() };
        key.on_sample(s, true, tx, b);
    }
}

/// A pass of the board's net loop at `ms` for the key path and the DUC FIFO, as p2.rs's
/// `tick_key` and `sync_tx_state` with the underrun check of its limits step: the tick, the
/// relays, the FIFO keyed at the pass that keys, from `KeyPath::underflow_from` (or, `at_rf`,
/// from the RF-enable pass, as 73a8d45a did), then the underrun check (B10.5).
#[allow(clippy::too_many_arguments)]
fn duc_pass(key: &mut KeyPath, tx: &mut TxCore, ctx: &KeyContext, b: &mut Board, fifo: &mut g7250_radio::duc_fifo::DucFifo<20>, was: &mut bool, ms: u64, at_rf: bool) {
    b.now_us = ms * 1000;
    key.tick(ms, 500, 60_000, tx, b);
    coupler_quiet(key, tx, b, ms);
    key.poll_relays(ms, tx, ctx, b);
    let keyed = key.keyed().is_some();
    if keyed != *was {
        *was = keyed;
        let from = if at_rf { ms } else { key.underflow_from(ms) };
        if keyed { fifo.key(ms, key.duc_iq_in_use(), from) } else { fifo.unkey() }
    }
    let since = fifo.underflow_since();
    key.underrun(ms, since, UNDERRUN_MS, 500, tx, b);
    let keyed = key.keyed().is_some();
    if keyed != *was {
        *was = keyed;
        fifo.unkey();
    }
}

/// The emulator keying build's simulated P-TIM-2 underrun time (calset values::simulated).
const UNDERRUN_MS: u32 = 75;

/// A PTT edge at `edge` ms needing `hz` (DUC0), held, with no DUC I&Q at all (T-B10-32: host
/// muted, auto feed off), a High Priority packet every 10 ms: (the ms the key landed, the ms of
/// the underrun's unkey).
fn underrun_after_edge(key: &mut KeyPath, tx: &mut TxCore, ctx: &KeyContext, b: &mut Board, edge: u64, hz: u64, at_rf: bool) -> (u64, u64) {
    let mut fifo = g7250_radio::duc_fifo::DucFifo::<20>::new();
    let mut was = false;
    let ctx = KeyContext { freq_in_range: key.state_of(hz).is_some(), ..*ctx };
    let pkt = |on: bool| Requests { ptt: on, duc0: Some(phase(hz)), ..hp() };
    b.now_us = edge * 1000;
    key.on_high_priority(pkt(true), edge, tx, &ctx, b);
    let (mut keyed_at, mut off) = (None, None);
    for ms in edge + 1..edge + 300 {
        if (ms - edge).is_multiple_of(10) {
            b.now_us = ms * 1000;
            key.on_high_priority(pkt(true), ms, tx, &ctx, b);
        }
        duc_pass(key, tx, &ctx, b, &mut fifo, &mut was, ms, at_rf);
        if was && keyed_at.is_none() {
            keyed_at = Some(ms);
        }
        if keyed_at.is_some() && !was {
            off = Some(ms);
            break;
        }
    }
    assert_eq!(key.tx_state() >> 16 & 0xFF, 3, "unkeyed by the underrun (reason 3)");
    (keyed_at.expect("keyed"), off.expect("unkeyed"))
}

/// Unkeyed by a release and the unkey run done, `gap` ms later: the ms now.
fn release_and_settle(key: &mut KeyPath, tx: &mut TxCore, ctx: &KeyContext, b: &mut Board, gap: u64) -> u64 {
    let t = b.now_us / 1000 + 1;
    b.now_us = t * 1000;
    key.on_high_priority(Requests { ptt: false, ..hp() }, t, tx, ctx, b);
    assert_eq!(key.keyed(), None);
    for ms in t + 1..t + gap {
        b.now_us = ms * 1000;
        key.tick(ms, 500, 60_000, tx, b);
        coupler_quiet(key, tx, b, ms);
        key.poll_relays(ms, tx, ctx, b);
    }
    assert!(!b.unkey.pending(), "the unkey run done");
    t + gap
}

#[test]
fn with_no_duc_i_q_the_underrun_unkeys_75_to_85_ms_after_the_key_of_a3_1a_not_after_rf_enable_b10_5_70abc7dd() {
    // emu's T-B10-32 on 73a8d45a (tb: no I&Q, PTT 0 then 1): the relays already at the band's TX
    // state, so the key sequence's first step is the key of A3.1a (spec 70abc7dd); its settle
    // (t_settle, 20 ms) comes before RF enable. B10.5: the unkey between the underrun time and
    // that + 10 ms after the key. On 73a8d45a the FIFO's underflow started at RF enable: the
    // unkey came 75 ms after it, about 96 ms after the key (the `at_rf` run below).
    for at_rf in [false, true] {
        let (mut key, mut tx, ctx, mut b) = keyed(MODE);
        let edge = release_and_settle(&mut key, &mut tx, &ctx, &mut b, 60);
        let (rf_ms, off) = underrun_after_edge(&mut key, &mut tx, &ctx, &mut b, edge, HZ, at_rf);
        assert!(rf_ms >= edge + 20, "RF enabled after the sequence's settle: {} ms", rf_ms - edge);
        let after_key = off - edge;
        if at_rf {
            assert!(after_key > 85, "73a8d45a's reading, from RF enable: {after_key} ms after the key");
        } else {
            assert!((75..=85).contains(&after_key), "the unkey {after_key} ms after the key of A3.1a (B10.5: 75 to 85)");
        }
    }
}

#[test]
fn with_an_rf_path_change_the_underrun_counts_from_the_end_of_the_one_settle_b10_5_70abc7dd() {
    // A PTT edge whose DUC0 needs another band: the relays move and the key sequence's settle is
    // item 3's wait (13777f6f), so the key of A3.1a is its end (spec 70abc7dd), the pass that
    // keys: the unkey 75 to 85 ms after it (emu: the image meets B10.5 here).
    let (mut key, mut tx, ctx, mut b) = keyed(MODE);
    let edge = release_and_settle(&mut key, &mut tx, &ctx, &mut b, 60);
    let (keyed_ms, off) = underrun_after_edge(&mut key, &mut tx, &ctx, &mut b, edge, 7_100_000, false);
    assert!(keyed_ms >= edge + 20, "a relay move: the settle first ({} ms)", keyed_ms - edge);
    assert!((75..=85).contains(&(off - keyed_ms)), "the unkey {} ms after the settle's end", off - keyed_ms);
}

/// tb's set with P-RF-2's `recommand_before_settled` (byte 4) as given.
fn set_with_recommand(on: bool) -> std::vec::Vec<u8> {
    let s = tb_set();
    let i = s.windows(6).position(|w| w == b"P-RF-2").expect("P-RF-2") + 6 + 2;
    let mut s = s;
    s[i + 4] = on as u8;
    s
}

#[test]
fn a_key_given_up_in_its_settle_moves_t_and_r_back_only_once_settled_when_p_rf_2_forbids_a_recommand_his_07() {
    // Gate on T-B10-51 (HIS-07): a release inside the key sequence's settle gives the key up with
    // RF never on (emu on 73a8d45a: T/R to TX at +0.38 ms, back at +19.5). With P-RF-2's
    // recommand_before_settled clear, the T/R elements go back only once t_settle from their
    // command has passed; with it set (tb's set), at the give-up. On 73a8d45a both at once.
    // `unlatched`: given up by the board instead (chain A no longer holds the TX frame: KeyRun::
    // abandon, as main.rs's Err branch and the emulator keying build's identity check do), the
    // settle's end kept for the unkey (gate's (1) on e48992ba).
    for (allowed, unlatched) in [(true, false), (false, false), (false, true)] {
        let (mut key, mut tx, ctx, mut b) = keyed_from(&set_with_recommand(allowed), MODE, None);
        let t_settle = b.timing.expect("timing").t_settle_us as u64;
        assert_eq!(b.timing.expect("timing").recommand_before_settled, allowed);
        let edge = release_and_settle(&mut key, &mut tx, &ctx, &mut b, 60);
        let ctx2 = KeyContext { freq_in_range: key.state_of(7_100_000).is_some(), ..ctx };
        let pkt = |on: bool| Requests { ptt: on, duc0: Some(phase(7_100_000)), ..hp() };
        b.now_us = edge * 1000;
        b.seq.now_us = b.now_us;
        b.seq.unkey_log.clear();
        key.on_high_priority(pkt(true), edge, &mut tx, &ctx2, &mut b);
        let tr = b.seq.tr_us.expect("the key sequence's T/R step at the edge");
        assert!(tr >= edge * 1000, "this edge's T/R step");
        let release = edge + 5;
        let mut ever = false;
        for ms in edge + 1..edge + 60 {
            b.now_us = ms * 1000;
            if ms == release {
                if unlatched {
                    b.chain_a.latched(false);
                } else {
                    key.on_high_priority(pkt(false), ms, &mut tx, &ctx2, &mut b);
                }
            }
            key.tick(ms, 500, 60_000, &mut tx, &mut b);
            coupler_quiet(&mut key, &mut tx, &mut b, ms);
            key.poll_relays(ms, &mut tx, &ctx2, &mut b);
            ever |= key.keyed().is_some();
        }
        assert!(!ever && b.seq.rf_off_us.is_some(), "given up, no RF");
        let back = b.seq.unkey_log.iter().find(|(s, _)| *s == Some(UnkeyStep::TrBiasChainABack)).map(|(_, t)| *t).expect("T/R back");
        if allowed {
            assert_eq!(back, release * 1000, "a re-command before settled allowed: at the give-up");
        } else if unlatched {
            assert!(back >= tr + t_settle, "abandoned by the board: T/R back {} us after its command, t_settle {t_settle}", back - tr);
        } else {
            assert!(back >= tr + t_settle, "T/R back {} us after its command, t_settle {t_settle}", back - tr);
            assert!(back <= tr + t_settle + 2_000, "and at the pass right after it");
        }
    }
}

#[test]
fn a_stale_stop_during_the_settle_releases_the_waiting_ptt_key_b11_6a() {
    // fw-m4 on 73a8d45a: KeyPath::stop_packet judged the release rule by the key in force only,
    // so a stale stop (run 0, PTT read as 0) in numbered mode during the key sequence's settle
    // released nothing and the key went on to RF. Now the key waiting counts as keyed.
    let (mut key, mut tx, ctx, mut b) = keyed(MODE);
    let edge = release_and_settle(&mut key, &mut tx, &ctx, &mut b, 60);
    // Numbered mode: three newer non-zero numbers, then the edge in the fourth.
    for (i, ms) in [edge - 30, edge - 20, edge - 10].into_iter().enumerate() {
        b.now_us = ms * 1000;
        key.on_high_priority(Requests { ptt: false, seq: 100 + i as u32, ..hp() }, ms, &mut tx, &ctx, &mut b);
    }
    b.now_us = edge * 1000;
    key.on_high_priority(Requests { ptt: true, seq: 103, ..hp() }, edge, &mut tx, &ctx, &mut b);
    assert!(key.keyed_or_keying() && key.keyed().is_none(), "the key sequence under way");
    let before = key.order.release;
    b.now_us = (edge + 5) * 1000;
    assert!(!key.stop_packet(90, edge + 5, &mut tx, &mut b), "a stale stop: discarded, the session runs on");
    assert_eq!(key.order.release - before, 1, "counted as a release");
    let mut ever = false;
    for ms in edge + 6..edge + 60 {
        b.now_us = ms * 1000;
        key.tick(ms, 500, 60_000, &mut tx, &mut b);
        coupler_quiet(&mut key, &mut tx, &mut b, ms);
        key.poll_relays(ms, &mut tx, &ctx, &mut b);
        ever |= key.keyed().is_some();
    }
    assert!(!ever && !key.keyed_or_keying(), "given up: no RF");
}
