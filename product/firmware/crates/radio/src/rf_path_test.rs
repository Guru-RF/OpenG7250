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

    #[test]
    fn every_request_but_rf_path_test_and_the_reads_ends_the_test_state_0125() {
        for c in Command::ALL {
            let read = matches!(c, Command::Identify | Command::GetStats | Command::GetChallenge | Command::GetConfig | Command::ReadLog | Command::UpdateStatus | Command::GetCalibration | Command::GetSensorsRaw);
            assert_eq!(ends_test_state(c), !(read || c == Command::RfPathTest), "{c:?}");
        }
        assert!(ends_test_state(Command::SetMeasurementFlag) && ends_test_state(Command::SetConfig) && ends_test_state(Command::Restart));
    }
}
