// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! How a receive session went, from this host's side (PLAN 27): the times of the status packets
//! from the moment `start` returned (the run packet sent), whether a takeover notice came, and
//! when it ended. One line shows whether a short count came from a late start, a gap or an early
//! end. The live session case and `check` print the same line.

/// The status packets' times in ms after the run packet, and the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    pub status_ms: Vec<u64>,
    pub taken_over: bool,
    /// When it ended, in ms after the run packet.
    pub end_ms: u64,
    /// This host sent the stop at `end_ms` (otherwise: the counting window closed then).
    pub stopped: bool,
}

impl Timeline {
    /// One line: the count, the first and last status packet, the longest gap, how it ended.
    pub fn text(&self) -> String {
        let gap = self.status_ms.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0);
        let ended = match (self.taken_over, self.stopped) {
            (true, _) => "a takeover notice came (another host's session)",
            (false, true) => "ended by this host's stop",
            (false, false) => "the counting window closed",
        };
        match (self.status_ms.first(), self.status_ms.last()) {
            (Some(a), Some(b)) => format!(
                "{} status packets: the first {a} ms after the run packet, the last at {b} ms, the longest gap {gap} ms; {ended} at {} ms",
                self.status_ms.len(),
                self.end_ms
            ),
            _ => format!("no status packet; {ended} at {} ms", self.end_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line() {
        let t = Timeline { status_ms: vec![5, 55, 160, 1967], taken_over: false, end_ms: 2151, stopped: true };
        assert_eq!(t.text(), "4 status packets: the first 5 ms after the run packet, the last at 1967 ms, the longest gap 1807 ms; ended by this host's stop at 2151 ms");
        let w = Timeline { stopped: false, end_ms: 2000, ..t.clone() };
        assert!(w.text().ends_with("; the counting window closed at 2000 ms"));
        let o = Timeline { taken_over: true, ..t };
        assert!(o.text().contains("a takeover notice came (another host's session) at 2151 ms"));
        assert_eq!(Timeline { end_ms: 2000, ..Default::default() }.text(), "no status packet; the counting window closed at 2000 ms");
    }
}
