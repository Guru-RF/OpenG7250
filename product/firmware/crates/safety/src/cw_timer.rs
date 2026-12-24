// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The CW keyer on a timer (spec's reading of 21 Dec, item (2): B10.5a item 6's tolerance, ±1 ms
//! or 2 %, holds for every mark and space, so the keyer's edges come on a timer, not at the net
//! task's ticks; gate's terms on the design).
//!
//! One keyer, in a cell the board keeps under a critical-section lock ([`CwShared`]). The key
//! path (the net task) gives it its inputs at every tick and paddle edge ([`CwShared::sync`]) and
//! reads it back as a mirror for its own decisions (the hang delay, the 1 s cap, RF commanded);
//! a timer task on the safety executor steps it at the actual microsecond of each edge and
//! drives the element output. Gate's terms:
//! - The timer only steps the keyer and drives the element output, and only while the key path
//!   has the key in force past the key sequence's RF step (`active`, set from the key path's
//!   source, which is set only once the key sequence reached RF). It never keys, arms, unkeys or
//!   touches a pin, a DAC, the FPGA bus or SPI6; key, unkey, the cap and the hang stay with the
//!   key path.
//! - Unkey and faults win in every order: the timer copies the cell out ([`CwShared::snapshot`]),
//!   steps outside the lock ([`step`]), and copies back ([`CwShared::commit`]) only if nothing
//!   changed meanwhile (the generation) and the key is still in force; else its step is dropped.
//!   The board's unkey (its fault entry's too) forces the output off under the lock
//!   ([`CwShared::force_off`]), after any write the timer made.
//! - The lock is held only to copy in and out, no loop: the keyer's step runs outside it.

use crate::cw::{CwKeyer, DucSettings};

/// The keyer and its inputs, as the board keeps them under its lock.
#[derive(Clone, Copy, Debug)]
pub struct CwShared {
    /// Raised at every change of the inputs and at every forced stop: a timer step taken on an
    /// older copy is dropped.
    generation: u32,
    /// The key path has the key in force (its source set, past the RF step).
    active: bool,
    dot: bool,
    dash: bool,
    duc: DucSettings,
    /// The key path's generation of `duc` last taken.
    duc_generation: u32,
    keyer: CwKeyer,
    /// The element output as last written.
    out: bool,
}

/// What the timer copies out under the lock.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    generation: u32,
    active: bool,
    dot: bool,
    dash: bool,
    duc: DucSettings,
    keyer: CwKeyer,
}

/// The timer's step outside the lock: the keyer advanced to `now_us`, whether a mark is on, and
/// when its next edge is due (`None`: only a change of the inputs wakes the timer).
pub fn step(s: &Snapshot, now_us: u64) -> (CwKeyer, bool, Option<u64>) {
    let mut k = s.keyer;
    if !s.active {
        return (k, false, None);
    }
    let on = k.step_us(now_us, s.dot, s.dash, &s.duc);
    // Only a time still ahead (a strict-spacing wait already over is no edge).
    let next = k.next_edge_us(&s.duc).filter(|&n| n > now_us);
    (k, on, next)
}

impl Default for CwShared {
    fn default() -> Self {
        Self::new()
    }
}

impl CwShared {
    pub const fn new() -> Self {
        CwShared {
            generation: 0,
            active: false,
            dot: false,
            dash: false,
            // All zero, so the board's static cell goes to .bss (the flash trim): the key path's
            // first sync (its generation starts at 1) brings the settings in force.
            duc: DucSettings::ZERO,
            duc_generation: 0,
            keyer: CwKeyer::new(),
            out: false,
        }
    }

    /// The key path's inputs (KeyPath::run_keyer, at every tick and paddle edge): whether the key
    /// is in force, the paddles as the keyer takes them, the DUC settings in force and their
    /// generation (the key path's count of setting changes: compared instead of the 13 fields;
    /// the flash trim). Returns the keyer as the timer left it (the key path's mirror) and whether
    /// the inputs changed (the board then wakes the timer). A change from inactive to active
    /// starts a fresh keyer; to inactive, stops it (the output is the unkey's:
    /// [`CwShared::force_off`]).
    ///
    /// Gate's 242 N1: a change to inactive also takes the output off here, under the same lock
    /// (the third value: true when the caller must write it off now), not only at the board's
    /// unkey (force_off).
    pub fn sync(&mut self, active: bool, dot: bool, dash: bool, duc: &DucSettings, duc_generation: u32) -> (CwKeyer, bool, bool) {
        let changed = active != self.active || dot != self.dot || dash != self.dash || duc_generation != self.duc_generation;
        let mut off = false;
        if changed {
            if !active && self.active {
                off = core::mem::replace(&mut self.out, false);
            }
            self.duc_generation = duc_generation;
            self.generation = self.generation.wrapping_add(1);
            if active != self.active {
                self.keyer = CwKeyer::new();
            }
            self.active = active;
            self.dot = dot;
            self.dash = dash;
            self.duc = *duc;
        }
        (self.keyer, changed, off)
    }

    /// The timer's copy in.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot { generation: self.generation, active: self.active, dot: self.dot, dash: self.dash, duc: self.duc, keyer: self.keyer }
    }

    /// The timer's copy out: the keyer it stepped on `snap`, and whether a mark is on. Taken only
    /// if nothing changed since `snap` and the key is still in force; returns the output to
    /// write now, under the lock (`Some(on)` on a change), else `None`.
    pub fn commit(&mut self, snap: &Snapshot, keyer: CwKeyer, on: bool) -> Option<bool> {
        if snap.generation != self.generation || !self.active {
            return None;
        }
        self.keyer = keyer;
        if on != self.out {
            self.out = on;
            Some(on)
        } else {
            None
        }
    }

    /// The unkey (the key path's, a fault entry's): the keyer stops, the key is no longer in
    /// force, and any later timer step on an older copy is dropped. Returns true if the output
    /// was on and must be written off now, under the lock.
    pub fn force_off(&mut self) -> bool {
        self.generation = self.generation.wrapping_add(1);
        self.active = false;
        self.keyer = CwKeyer::new();
        core::mem::replace(&mut self.out, false)
    }

    /// The keyer as it stands (the key path's mirror, read after the timer's step).
    pub fn keyer(&self) -> CwKeyer {
        self.keyer
    }

    /// The element output as last written.
    pub fn out(&self) -> bool {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 20 wpm (T 60 ms), iambic, the paddle bits as the key path gives them.
    fn duc() -> DucSettings {
        DucSettings { iambic: true, speed_wpm: 20, ..DucSettings::SESSION_START }
    }

    /// The timer: every step at the exact edge the keyer names, from `t0` to `until`, with each
    /// output change and its time.
    fn run(c: &mut CwShared, t0: u64, until: u64) -> Vec<(u64, bool)> {
        let mut out = Vec::new();
        let mut t = t0;
        loop {
            let snap = c.snapshot();
            let (k, on, next) = step(&snap, t);
            if let Some(o) = c.commit(&snap, k, on) {
                out.push((t, o));
            }
            match next {
                Some(n) if n <= until => t = n.max(t),
                _ => return out,
            }
        }
    }

    #[test]
    fn the_timer_places_every_mark_and_space_at_its_microsecond_b10_5a_item_6() {
        // A dot held from 1000 us: marks of 60 000 us and spaces of 60 000 us, exactly, at
        // non-millisecond times too (B10.5a item 6: ±1 ms or 2 %).
        let mut c = CwShared::new();
        let (_, changed, _) = c.sync(true, true, false, &duc(), 1);
        assert!(changed);
        let edges = run(&mut c, 1_337, 400_000);
        assert_eq!(&edges[..4], &[(1_337, true), (61_337, false), (121_337, true), (181_337, false)]);
        // 45 wpm (T 26 667 us): the boundaries in us, not rounded per element to ms.
        let mut c = CwShared::new();
        let d = DucSettings { speed_wpm: 45, ..duc() };
        c.sync(true, true, false, &d, 2);
        let edges = run(&mut c, 0, 200_000);
        assert_eq!(&edges[..4], &[(0, true), (26_666, false), (53_332, true), (79_998, false)]);
    }

    /// Gate's (1) and (5) on TIM7: the timer wakes at the edge the keyer names, or after at most
    /// 65 ms when the edge is later (a step at an instant with no edge changes nothing); the
    /// mark's end is stamped on the keyer's clock (the key path's), at the exact edge, so the key
    /// path's hang delay runs from it (T-A3-51).
    #[test]
    fn tim7_paced_steps_place_the_edges_and_the_mark_end_on_the_key_path_s_clock() {
        // 4 wpm (T 300 ms): a dash's mark 900 ms, longer than one 65 ms wait.
        let d = DucSettings { iambic: true, speed_wpm: 4, ..DucSettings::SESSION_START };
        let mut c = CwShared::new();
        c.sync(true, false, true, &d, 1);
        let (mut t, mut edges, mut wakes) = (1_000u64, Vec::new(), 0);
        loop {
            let snap = c.snapshot();
            let (k, on, next) = step(&snap, t);
            if let Some(o) = c.commit(&snap, k, on) {
                edges.push((t, o));
            }
            wakes += 1;
            let Some(n) = next else { break };
            if edges.len() == 2 {
                break;
            }
            // TIM7: the edge's wait, at most 65 ms.
            t += (n - t).clamp(1, 65_000);
        }
        assert_eq!(edges, vec![(1_000, true), (901_000, false)], "the dash's mark, edge to edge");
        assert!(wakes >= 900 / 65, "chained in 65 ms steps: {wakes} wakes");
        assert_eq!(c.keyer().last_mark_end_us(), Some(901_000), "the mark's end on the keyer's clock");
    }

    #[test]
    fn an_unkey_between_the_timer_s_copy_in_and_copy_out_leaves_the_output_off() {
        // Gate's terms: the timer reads the cell, the key path unkeys (or a fault entry does)
        // before the timer writes back: its step is dropped, the output stays off.
        let mut c = CwShared::new();
        c.sync(true, true, false, &duc(), 1);
        let snap = c.snapshot();
        let (k, on, _) = step(&snap, 5_000);
        assert!(on, "the step would key a mark");
        assert!(!c.force_off(), "nothing was on yet");
        assert_eq!(c.commit(&snap, k, on), None, "the unkey wins: no write");
        assert!(!c.out());
        // And with the output on: the unkey writes it off, and the late step does not turn it on.
        let mut c = CwShared::new();
        c.sync(true, true, false, &duc(), 1);
        let s1 = c.snapshot();
        let (k, on, _) = step(&s1, 0);
        assert_eq!(c.commit(&s1, k, on), Some(true));
        let s2 = c.snapshot();
        let (k2, on2, _) = step(&s2, 30_000);
        assert!(c.force_off(), "the unkey writes the output off");
        assert_eq!(c.commit(&s2, k2, on2), None);
        assert!(!c.out());
        // A paddle change between copy in and out drops the step too (the timer steps again).
        let mut c = CwShared::new();
        c.sync(true, true, false, &duc(), 1);
        let s = c.snapshot();
        let (k, on, _) = step(&s, 0);
        c.sync(true, false, true, &duc(), 1);
        assert_eq!(c.commit(&s, k, on), None);
    }

    /// Gate's 242 N1: the key path's change to inactive takes the output off in sync itself.
    #[test]
    fn a_sync_to_inactive_takes_the_output_off_under_the_same_lock_242_n1() {
        let mut c = CwShared::new();
        c.sync(true, true, false, &duc(), 1);
        let s = c.snapshot();
        let (k, on, _) = step(&s, 0);
        assert_eq!(c.commit(&s, k, on), Some(true));
        let (_, changed, off) = c.sync(false, false, false, &duc(), 1);
        assert!(changed && off, "the output to write off now");
        assert!(!c.out());
        let (_, _, off) = c.sync(false, false, false, &duc(), 1);
        assert!(!off, "once");
    }

    #[test]
    fn the_timer_steps_nothing_and_writes_nothing_while_the_key_is_not_in_force() {
        let mut c = CwShared::new();
        c.sync(false, true, false, &duc(), 1);
        let snap = c.snapshot();
        let (k, on, next) = step(&snap, 10_000);
        assert!(!on && next.is_none());
        assert_eq!(c.commit(&snap, k, on), None);
        // Inactive to active starts a fresh keyer; the mirror is the timer's keyer.
        let (m, changed, _) = c.sync(true, true, false, &duc(), 1);
        assert!(changed && !m.mark_on());
        let edges = run(&mut c, 20_000, 30_000);
        assert_eq!(edges, vec![(20_000, true)]);
        let (m, changed, _) = c.sync(true, true, false, &duc(), 1);
        assert!(!changed && m.mark_on(), "the mirror shows the timer's mark");
    }
}
