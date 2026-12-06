// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `RF_PATH_TEST` (0x0071; 0125 (a); Table A1-2, Annex M, Annex P "Measurement build"): one
//! unkeyed test state of chain A and the T/R lines, for the RF-path checks of protocol 0.7.
//! A measurement build only (feature `measurement`); a release answers 16 and has none of this.
//!
//! The test state latches a chain A frame with PA10 enabled and sets the T/R lines to their
//! receive or transmit levels ([HIS] HIS 85), unkeyed, with PB14 held low (drive and bias at
//! VrefL) for its whole time. It ends, with every output of Table A3-6b back at its safe level
//! (PB14 last), on frame 0 with T/R state 0, 2 s after the last `RF_PATH_TEST`, at a session
//! start, a fault entry or a reset, and at any management request other than `RF_PATH_TEST` and
//! the reads. The board drives the outputs ([`Outputs`]); this module holds the rules.

use g7250_proto::mgmt::Command;

/// The test state ends this long after the last `RF_PATH_TEST`, ms.
pub const HOLD_MS: u64 = 2_000;

/// The board's outputs of the test state.
pub trait Outputs {
    /// Latch chain A `frame` with PA10 enabled and set the T/R lines to their transmit levels
    /// (`tx`) or receive levels, PB14 held low. Returns the uptime, µs, at which the outputs
    /// changed (the reply's value).
    fn set(&mut self, frame: u8, tx: bool) -> u64;
    /// Every output of Table A3-6b back to its safe level, PB14 released last. Returns the
    /// uptime, µs, at which they were back.
    fn safe(&mut self) -> u64;
}

/// The board's pins of a test state, one step each ([HIS] HIS 85 "SPI1", "Keying").
pub trait Pins {
    /// The TX path check judges PB14 and the bias channels alone (`true`, before the first pin
    /// moves) or every pin again (`false`, once all are back) (A3.6b's exception).
    fn pb14_judged_only(&mut self, on: bool);
    /// Chain A's output enable PA10 (active low): `true` drives it low.
    fn chain_a_enabled(&mut self, on: bool);
    /// Shift `frame` into chain A and latch it: one rising edge of PA11 directly after the
    /// frame has left SPI1, nothing else on SPI1 between.
    fn chain_a(&mut self, frame: u8);
    /// The T/R lines at their transmit (`true`) or receive levels.
    fn tr_lines(&mut self, tx: bool);
    /// Every output of Table A3-6b at its safe level, in its order: PB14 last.
    fn tx_path_safe(&mut self);
    /// The uptime, µs.
    fn now_us(&mut self) -> u64;
}

/// [`Outputs`] over [`Pins`]: the order of a test state's pin changes. PA10 stays high until a
/// frame with bit 7 clear (0x00) has been latched, at the start of every test state; the end
/// raises PA10 first, clears chain A, then puts every TX-side output back, PB14 last ([HIS] HIS
/// 85: chain A cleared with PA10 high first; Table A3-6b).
pub struct Sequencer<P> {
    pins: P,
    /// PA10 is low: the 0x00 frame was latched first.
    enabled: bool,
}

impl<P: Pins> Sequencer<P> {
    pub const fn new(pins: P) -> Self {
        Sequencer { pins, enabled: false }
    }
    pub fn pins(&self) -> &P {
        &self.pins
    }
    pub fn pins_mut(&mut self) -> &mut P {
        &mut self.pins
    }
}

impl<P: Pins> Outputs for Sequencer<P> {
    fn set(&mut self, frame: u8, tx: bool) -> u64 {
        self.pins.pb14_judged_only(true);
        if !self.enabled {
            self.pins.chain_a(0x00);
            self.pins.chain_a_enabled(true);
            self.enabled = true;
        }
        self.pins.chain_a(frame);
        self.pins.tr_lines(tx);
        self.pins.now_us()
    }

    fn safe(&mut self) -> u64 {
        self.pins.chain_a_enabled(false);
        self.enabled = false;
        self.pins.chain_a(0x00);
        self.pins.tx_path_safe();
        self.pins.pb14_judged_only(false);
        self.pins.now_us()
    }
}

/// Whether a test state stands, and since its last request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TestState {
    last_ms: Option<u64>,
}

impl TestState {
    pub const fn new() -> Self {
        TestState { last_ms: None }
    }

    pub fn active(&self) -> bool {
        self.last_ms.is_some()
    }

    /// A request the handler accepted: frame 0 with T/R state 0 ends the test state, anything
    /// else sets it (again) and restarts the 2 s. Returns the uptime of the change, µs.
    pub fn request(&mut self, frame: u8, tx: bool, now_ms: u64, out: &mut dyn Outputs) -> u64 {
        if frame == 0 && !tx {
            self.last_ms = None;
            return out.safe();
        }
        self.last_ms = Some(now_ms);
        out.set(frame, tx)
    }

    /// The test state ends now (a session start, a fault entry, another management request).
    /// True if one stood.
    pub fn end(&mut self, out: &mut dyn Outputs) -> bool {
        if self.last_ms.take().is_some() {
            out.safe();
            true
        } else {
            false
        }
    }

    /// Every pass: the test state ends 2 s after the last request. True if it ended now.
    pub fn poll(&mut self, now_ms: u64, out: &mut dyn Outputs) -> bool {
        if self.last_ms.is_some_and(|t| now_ms.saturating_sub(t) >= HOLD_MS) {
            return self.end(out);
        }
        false
    }
}

/// Whether a management request ends a test state: any but `RF_PATH_TEST` and the reads (those
/// that write nothing; `GET_CHALLENGE` too, which the next authenticated `RF_PATH_TEST` needs).
pub fn ends_test_state(cmd: Command) -> bool {
    !matches!(
        cmd,
        Command::RfPathTest
            | Command::Identify
            | Command::GetStats
            | Command::GetChallenge
            | Command::GetConfig
            | Command::ReadLog
            | Command::UpdateStatus
            | Command::GetCalibration
            | Command::GetSensorsRaw
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Board {
        log: std::vec::Vec<(u8, bool)>,
        safe: usize,
        t: u64,
    }
    impl Outputs for Board {
        fn set(&mut self, frame: u8, tx: bool) -> u64 {
            self.log.push((frame, tx));
            self.t += 1;
            self.t
        }
        fn safe(&mut self) -> u64 {
            self.safe += 1;
            self.t += 1;
            self.t
        }
    }

    #[test]
    fn a_test_state_holds_until_frame_0_with_rx_or_2_s_after_the_last_request_0125() {
        let mut b = Board::default();
        let mut s = TestState::new();
        assert!(!s.active());
        assert_eq!(s.request(0x41, false, 100, &mut b), 1);
        assert!(s.active());
        assert_eq!(b.log, [(0x41, false)]);
        // Another request restarts the 2 s; the T/R lines to their transmit levels.
        s.request(0x41, true, 1_500, &mut b);
        assert!(!s.poll(3_499, &mut b) && s.active(), "1999 ms after the last");
        assert!(s.poll(3_500, &mut b) && !s.active(), "2 s after the last");
        assert_eq!(b.safe, 1);
        assert!(!s.poll(9_000, &mut b) && b.safe == 1, "once");
        // Frame 0 with T/R state 0 ends it at once; frame 0 with T/R 1 is a test state.
        s.request(0, true, 10_000, &mut b);
        assert!(s.active());
        assert_eq!(s.request(0, false, 10_001, &mut b), b.t);
        assert!(!s.active() && b.safe == 2);
        // An end with none standing changes nothing.
        assert!(!s.end(&mut b) && b.safe == 2);
        s.request(1, false, 20_000, &mut b);
        assert!(s.end(&mut b) && b.safe == 3);
    }

    #[derive(Debug, PartialEq, Eq, Clone, Copy)]
    enum Op {
        Judged(bool),
        Oe(bool),
        ChainA(u8),
        Tr(bool),
        TxPathSafe,
    }
    #[derive(Default)]
    struct Rec(std::vec::Vec<Op>);
    impl Pins for Rec {
        fn pb14_judged_only(&mut self, on: bool) {
            self.0.push(Op::Judged(on));
        }
        fn chain_a_enabled(&mut self, on: bool) {
            self.0.push(Op::Oe(on));
        }
        fn chain_a(&mut self, frame: u8) {
            self.0.push(Op::ChainA(frame));
        }
        fn tr_lines(&mut self, tx: bool) {
            self.0.push(Op::Tr(tx));
        }
        fn tx_path_safe(&mut self) {
            self.0.push(Op::TxPathSafe);
        }
        fn now_us(&mut self) -> u64 {
            self.0.len() as u64
        }
    }

    #[test]
    fn the_outputs_clear_chain_a_with_pa10_high_first_and_end_with_pa10_first_and_pb14_last_0125() {
        // [HIS] HIS 85: PA10 high until a frame with bit 7 clear is latched; each check clears
        // chain A with PA10 high first. The TX path check judges PB14 alone from before the
        // first pin moves until every pin is back.
        let mut s = Sequencer::new(Rec::default());
        s.set(0x81, true);
        assert_eq!(s.pins().0, [Op::Judged(true), Op::ChainA(0), Op::Oe(true), Op::ChainA(0x81), Op::Tr(true)]);
        // Enabled already: the next frame directly.
        s.pins_mut().0.clear();
        s.set(0x02, false);
        assert_eq!(s.pins().0, [Op::Judged(true), Op::ChainA(0x02), Op::Tr(false)]);
        // The end: PA10 high first, chain A cleared, then every TX-side output (PB14 last).
        s.pins_mut().0.clear();
        s.safe();
        assert_eq!(s.pins().0, [Op::Oe(false), Op::ChainA(0), Op::TxPathSafe, Op::Judged(false)]);
        // After an end the next test state clears chain A again with PA10 high.
        s.pins_mut().0.clear();
        s.set(0x01, false);
        assert_eq!(&s.pins().0[..3], [Op::Judged(true), Op::ChainA(0), Op::Oe(true)]);
    }

    #[test]
    fn every_request_but_rf_path_test_and_the_reads_ends_the_test_state_0125() {
        for c in Command::ALL {
            let read = matches!(c, Command::Identify | Command::GetStats | Command::GetChallenge | Command::GetConfig | Command::ReadLog | Command::UpdateStatus | Command::GetCalibration | Command::GetSensorsRaw);
            assert_eq!(ends_test_state(c), !(read || c == Command::RfPathTest), "{c:?}");
        }
        assert!(ends_test_state(Command::SetMeasurementFlag) && ends_test_state(Command::SetConfig) && ends_test_state(Command::Restart));
    }
}
