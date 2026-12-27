// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The RF-path relays in time: settle, RF gone, and the bounded wait of a TX request (M4 step 3;
//! A3.1b, A3.9a items 1, 1a, 2, 3, 3a; `docs/m4-plan.md`). Pure rules on simulated P-RF-2 and
//! P-RF-3 ([`Timing`]); the board calls nothing here yet.
//!
//! - **Settle** (A3.9a item 2): a key only `t_settle` after the last relay change.
//! - **RF gone** (item 1): after an unkey no relay moves until RF is gone, by a forward-power
//!   threshold `P_rf_off` or a guard time `t_rf_off` (P-RF-3), each wait bounded by
//!   `t_reset_wait` = 2 s (item 1a): at the bound with forward power still at or above
//!   `P_rf_off`, the fault `RF_NOT_KEYED`.
//! - **Bounded wait** (item 3): an edge whose RF-path state is not in place (or not settled, or
//!   RF still going) waits, at most `t_rf_off` + `t_settle` from the edge; a further change of the
//!   TX state, or the bound, refuses it (not latched); a receive-frequency change alone is
//!   deferred; an edge of another source is refused as keyed by another source.
//! - **No return to receive while an edge waits** (item 3a): the relays go straight to the TX
//!   state, one `t_settle` from the last command. Where a relay cannot be commanded again before
//!   it has settled (P-RF-2's second field), the command waits for the settle first.
//!
//! `t_rf_off` comes from P-RF-3 in both modes (0116, accepted 2026-12-05): in the guard-time
//! mode the guard time, in the threshold mode the measured bound on the decay to `P_rf_off`
//! after an unkey at the band maximum. It bounds the wait of item 3 and enters the 97.75 ms
//! check (B10.5's 98.75 ms less `t_step`, 0153) ([`Timing::within_key_latency`]); in the threshold mode RF still counts as gone only
//! below `P_rf_off`, and item 1a's 2 s fault stays.

use crate::tx::Source;

/// B10.5's key latency bound, µs: `t_rf_off` + [`T_STEP_US`] + `t_settle` at most 98.75 ms
/// (0153 (a), spec a3714140).
pub const KEY_LATENCY_BOUND_US: u64 = 98_750;

/// `t_step` (A3.9a item 3, 0153 (a)), µs: a firmware timing duty under A3.10. The time from
/// `t_rf_off` to RF gone being judged, plus the step from RF gone to the relay command, is at
/// most this at every unkey: the safety tick is due at RF gone's time (07d02618) and a key
/// through the relays settles once from the last relay command (13777f6f).
pub const T_STEP_US: u64 = 1_000;

/// The budget for `t_rf_off` + `t_settle` (the settle step's length in force), µs: B10.5's
/// bound less [`T_STEP_US`], 97.75 ms (Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1; 0153).
pub const KEY_BUDGET_US: u64 = KEY_LATENCY_BOUND_US - T_STEP_US;

/// The settle step's length at a key (A3.9a item 4, spec ed0cc27; 0088 item 4): `t_settle` from
/// the T/R command and the bias settle time from the bias write run at once, so the step lasts the
/// longer of them. Where the bias settle is the longer, this length takes `t_settle`'s place in
/// B10.5's bound ([`Timing::within_key_latency`]) and in P-RF-3 mode 1's guard time (97.75 ms minus
/// it; 0153). `bias_us` `None`: not known (HIS-12), `t_settle` alone; the key sequence refuses then
/// anyway (`keyseq::PinFacts::complete`). µs.
pub const fn settle_in_force_us(t_settle_us: u32, bias_us: Option<u32>) -> u64 {
    match bias_us {
        Some(b) if b > t_settle_us => b as u64,
        _ => t_settle_us as u64,
    }
}

/// [`settle_in_force_us`] with this build's bias settle time (`keyseq::FACTS`).
pub const fn build_settle_in_force_us(t_settle_us: u32) -> u64 {
    settle_in_force_us(t_settle_us, crate::keyseq::FACTS.bias_settle_us)
}

/// `t_reset_wait` (A1.9; A3.9a item 1a), µs.
pub const T_RESET_WAIT_US: u64 = 2_000_000;

/// How RF gone is judged (P-RF-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RfGoneBy {
    /// Forward power below `P_rf_off`, mW; `t_rf_off_us`, the measured decay bound (0116),
    /// bounds the wait of item 3 only, never judges RF gone.
    Threshold { p_rf_off_mw: u32, t_rf_off_us: u32 },
    /// A fixed guard time `t_rf_off` after the unkey, µs.
    Guard { t_rf_off_us: u32 },
}

/// P-RF-2 and P-RF-3, simulated until measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// `t_settle`, µs (above 0).
    pub t_settle_us: u32,
    /// Whether a relay may be commanded again before it has settled.
    pub recommand_before_settled: bool,
    pub rf_gone: RfGoneBy,
}

impl Timing {
    /// `t_rf_off` of P-RF-3, µs, in either mode (0116).
    pub fn t_rf_off_us(&self) -> u64 {
        match self.rf_gone {
            RfGoneBy::Guard { t_rf_off_us } | RfGoneBy::Threshold { t_rf_off_us, .. } => t_rf_off_us as u64,
        }
    }
    /// The bound of item 3 from the edge, µs: `t_rf_off` + `t_settle`, for an edge that waits on
    /// no unkey.
    pub fn wait_bound_us(&self) -> u64 {
        self.t_rf_off_us().wrapping_add(self.t_settle_us as u64)
    }
    /// The bound of item 3 for an edge that waits on an unkey (what it follows still keyed, or
    /// RF going), µs, from the later of the edge and the unkey: `t_rf_off` + [`T_STEP_US`] +
    /// `t_settle` (0153 (a)).
    pub fn wait_bound_after_unkey_us(&self) -> u64 {
        self.wait_bound_us().wrapping_add(T_STEP_US)
    }
    /// P-RF-3's row (B10.5): `t_rf_off` + the settle step's length at most [`KEY_BUDGET_US`]
    /// (97.75 ms), in both modes (0116), with this build's bias settle time (spec ed0cc27; 0153).
    pub fn within_key_latency(&self) -> bool {
        self.within_key_latency_with(crate::keyseq::FACTS.bias_settle_us)
    }
    /// [`Timing::within_key_latency`] with the bias settle time `bias_us`.
    pub fn within_key_latency_with(&self, bias_us: Option<u32>) -> bool {
        self.t_rf_off_us() + settle_in_force_us(self.t_settle_us, bias_us) <= KEY_BUDGET_US
    }
}

/// An RF-path state: the receive state the filter plan gives a receive frequency, or the TX
/// state of a `tx_band` entry (P-RF-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathState {
    Rx(u16),
    Tx(usize),
}

/// The receive state before the filter plan (P-RF-1) maps receive frequencies to states: one
/// that no TX state equals, so the first key always switches and waits `t_settle` (fail safe).
pub const RX_UNKNOWN: PathState = PathState::Rx(u16::MAX);

/// What an edge or a poll gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Key now: the state is in place and settled, and RF of the last transmission is gone.
    Key,
    /// The edge waits (item 3).
    Wait,
    Refused(Refusal),
}

/// Why a waiting or new edge is refused (A3.1a: not latched).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another source's edge while one waits (item 3: keyed by another source).
    KeyedByOther,
    /// A further change of the TX RF-path state during the wait.
    PathChanged,
    /// The bound `t_rf_off` + `t_settle` from the edge.
    Bound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wait {
    source: Source,
    need: PathState,
    bound_us: u64,
}

/// The relays of one RF path in time.
#[derive(Clone, Copy, Debug)]
pub struct Relays {
    timing: Timing,
    /// The state commanded last (the relays are there once settled).
    state: PathState,
    /// When the last relay command was given; settled at that plus `t_settle`.
    last_command_us: Option<u64>,
    /// A command that waits: RF not gone yet, or a relay not settled that cannot be re-commanded.
    pending: Option<PathState>,
    /// The unkey that RF must be gone after, while it is not.
    unkey_at_us: Option<u64>,
    /// A receive state deferred while keyed or while an edge waits (A3.1b, item 3).
    deferred_rx: Option<PathState>,
    wait: Option<Wait>,
    keyed: bool,
    /// The board's unkey sequence has not released SEND yet (A3.9a items 1 and 4: RF off, RF
    /// gone, SEND released, then the relays; no relay write while SEND is asserted; T-A3-76): no
    /// relay is commanded while set, whatever the relays' own guard time says.
    held: bool,
    /// The board's key sequence has its own settle step of at least t_settle after its T/R
    /// relay's command (keyseq KeyRun; `Keyer::key_settles`): a waiting edge keys as soon as the
    /// relays are commanded to its TX state, and that one settle covers the band relays and the
    /// key sequence's relays together (A3.9a items 2 and 3a: one t_settle from the last relay
    /// command; spec on T-A3-76 at 07d02618). Without it the edge keys once the relays settled.
    settle_in_key: bool,
}

impl Relays {
    pub fn new(timing: Timing, rx: PathState) -> Self {
        Relays { timing, state: rx, last_command_us: None, pending: None, unkey_at_us: None, deferred_rx: None, wait: None, keyed: false, held: false, settle_in_key: false }
    }

    pub fn state(&self) -> PathState {
        self.state
    }
    /// The timing these relays were made with (P-RF-2 and P-RF-3 as decoded).
    pub fn timing(&self) -> Timing {
        self.timing
    }
    pub fn waiting(&self) -> bool {
        self.wait.is_some()
    }
    /// An edge that needs `need` at `now` moves no relay: they are there, commanded and settled
    /// (T-B10-51: with `settle_in_key`, the key sequence's settle is otherwise item 3's wait).
    pub fn in_place(&self, need: PathState, now: u64) -> bool {
        self.pending.is_none() && self.state == need && self.settled(now)
    }

    fn settled(&self, now: u64) -> bool {
        self.last_command_us.is_none_or(|t| now >= t.wrapping_add(self.timing.t_settle_us as u64))
    }

    /// The board's unkey sequence holds SEND (see `held`): set by the key path at every pass from
    /// `Keyer::unkey_pending`, before the relays are polled.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Whether the key sequence settles after the relays' command (see `settle_in_key`): set by
    /// the key path with [`Relays::hold`], from `Keyer::key_settles`.
    pub fn settle_in_key(&mut self, on: bool) {
        self.settle_in_key = on;
    }

    /// RF of the last transmission is gone (item 1): by the guard time, or by `fwd_mw` below the
    /// threshold. True when no unkey is pending. Never while the board's unkey still holds SEND
    /// (`held`): one condition for every relay command, so the relays and the unkey sequence do
    /// not judge t_rf_off on two clocks (T-A3-76: the relays moved a pass before SEND was released).
    fn rf_gone(&self, now: u64, fwd_mw: Option<u32>) -> bool {
        if self.held {
            return false;
        }
        let Some(t) = self.unkey_at_us else { return true };
        match self.timing.rf_gone {
            RfGoneBy::Guard { t_rf_off_us } => now >= t.wrapping_add(t_rf_off_us as u64),
            RfGoneBy::Threshold { p_rf_off_mw, .. } => fwd_mw.is_some_and(|p| p < p_rf_off_mw),
        }
    }

    /// Command `s` now if the relays may move: RF gone, and settled or re-commandable. Else keep
    /// it pending.
    fn command(&mut self, s: PathState, now: u64, fwd_mw: Option<u32>) {
        // The state already commanded: no relay moves, and a command still pending for another
        // state is dropped (item 3a: a return to receive not completed, straight back).
        if s == self.state {
            self.pending = None;
            return;
        }
        if self.rf_gone(now, fwd_mw) && (self.timing.recommand_before_settled || self.settled(now)) {
            self.state = s;
            self.last_command_us = Some(now);
            self.pending = None;
        } else {
            self.pending = Some(s);
        }
    }

    /// A TX request edge of `source` at `now` that needs the TX state `need` (A3.1b "at every
    /// key"). `fwd_mw`: the forward power read now, if the hardware measures it.
    pub fn edge(&mut self, source: Source, need: PathState, now: u64, fwd_mw: Option<u32>) -> Outcome {
        if let Some(w) = self.wait
            && w.source != source
        {
            return Outcome::Refused(Refusal::KeyedByOther);
        }
        // Item 3a: whatever return to receive was due is not completed; straight to the TX state.
        // 0153 (a): an edge that waits on an unkey (what it follows still keyed, or RF going)
        // gets t_step more, from the later of the edge and the unkey; the unkey's own time
        // moves it on if it comes after the edge (Relays::unkey).
        if self.wait.is_none() {
            self.wait = Some(Wait { source, need, bound_us: self.wait_bound_at(now, self.keyed || self.unkey_at_us.is_some()) });
        }
        self.command(need, now, fwd_mw);
        self.poll(now, fwd_mw).unwrap_or(Outcome::Wait)
    }

    /// The TX state needed by the waiting edge changed (a DUC0 frequency on another entry, an
    /// RF-path field, an antenna or ATU change): the edge is refused (item 3).
    pub fn tx_state_changed(&mut self, need: PathState) -> Option<Outcome> {
        let w = self.wait?;
        if w.need == need {
            return None;
        }
        self.wait = None;
        Some(Outcome::Refused(Refusal::PathChanged))
    }

    /// A receive-frequency change to `rx` (A3.1b while unkeyed): deferred while keyed or while an
    /// edge waits, else commanded (once RF is gone).
    pub fn rx_changed(&mut self, rx: PathState, now: u64, fwd_mw: Option<u32>) {
        if self.keyed || self.wait.is_some() {
            self.deferred_rx = Some(rx);
        } else {
            self.command(rx, now, fwd_mw);
        }
    }

    /// Time passes: pending commands go out once they may, a waiting edge keys or hits its bound.
    /// `Some` only for a waiting edge's outcome.
    pub fn poll(&mut self, now: u64, fwd_mw: Option<u32>) -> Option<Outcome> {
        if let Some(p) = self.pending {
            self.command(p, now, fwd_mw);
        }
        if self.rf_gone(now, fwd_mw) {
            self.unkey_at_us = None;
        }
        let w = self.wait?;
        if self.pending.is_none() && self.state == w.need && (self.settled(now) || self.settle_in_key) && self.unkey_at_us.is_none() {
            self.wait = None;
            self.keyed = true;
            return Some(Outcome::Key);
        }
        if now >= w.bound_us {
            self.wait = None;
            self.back_to_rx(now, fwd_mw);
            return Some(Outcome::Refused(Refusal::Bound));
        }
        None
    }

    /// A waiting edge ends without a key (a session end, a drop of the arm, the request
    /// released): refused, not latched. The relays stay where they are.
    pub fn cancel(&mut self) {
        self.wait = None;
    }

    /// The relays allowed a key ([`Outcome::Key`]) that the TX core then refused (A3.1a): not
    /// keyed after all, so a deferred receive change can be applied.
    pub fn not_keyed(&mut self) {
        self.keyed = false;
    }

    /// The key ended (A3.9a item 4: RF off). No relay moves until RF is gone; then the deferred
    /// receive state is applied.
    pub fn unkey(&mut self, now: u64) {
        self.keyed = false;
        self.unkey_at_us = Some(now);
        // 0153 (a): an edge already waiting, on what was keyed, waits from the later of it and
        // this unkey.
        let after = self.wait_bound_at(now, true);
        if let Some(w) = self.wait.as_mut() {
            w.bound_us = w.bound_us.max(after);
        }
    }

    /// Item 3's bound for an edge (or an unkey) at `now`, µs (0153 (a)): t_rf_off + t_settle,
    /// with t_step when `on_unkey` (the edge waits on an unkey), from the later of `now` and the
    /// unkey. Out of line: inlined at its two callers it cost 208 bytes of flash (3174ca94).
    /// Wrapping adds here and in the time checks of this module, without the release build's
    /// overflow checks (the saving paired with 0153): µs times since start plus bounds under
    /// 100 ms (2.5 s for T_RESET_WAIT_US) cannot reach u64's range (about 580 000 years).
    #[inline(never)]
    fn wait_bound_at(&self, now: u64, on_unkey: bool) -> u64 {
        let base = self.timing.t_rf_off_us().wrapping_add(self.timing.t_settle_us as u64);
        if on_unkey {
            self.unkey_at_us.map_or(now, |u| u.max(now)).wrapping_add(base).wrapping_add(T_STEP_US)
        } else {
            now.wrapping_add(base)
        }
    }

    /// After RF is gone and with no edge waiting: back to the deferred receive state, if any.
    pub fn back_to_rx(&mut self, now: u64, fwd_mw: Option<u32>) {
        if self.keyed || self.wait.is_some() {
            return;
        }
        if let Some(rx) = self.deferred_rx.take() {
            self.command(rx, now, fwd_mw);
        }
    }

    /// Item 1a: at `t_reset_wait` from the unkey, forward power still at or above `P_rf_off`
    /// enters `RF_NOT_KEYED` (class 2). Only where the hardware measures forward power.
    pub fn rf_not_keyed_at_bound(&self, now: u64, fwd_mw: Option<u32>) -> bool {
        match (self.unkey_at_us, self.timing.rf_gone, fwd_mw) {
            (Some(t), RfGoneBy::Threshold { p_rf_off_mw, .. }, Some(p)) => now >= t.wrapping_add(T_RESET_WAIT_US) && p >= p_rf_off_mw,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TX: PathState = PathState::Tx(3);
    const TX2: PathState = PathState::Tx(4);
    const RX: PathState = PathState::Rx(3);
    const RX2: PathState = PathState::Rx(5);

    fn guard() -> Timing {
        Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Guard { t_rf_off_us: 5_000 } }
    }

    #[test]
    fn the_settle_step_s_length_replaces_t_settle_in_the_bound_where_the_bias_settle_is_longer_ed0cc27() {
        assert_eq!(settle_in_force_us(10_000, None), 10_000);
        assert_eq!(settle_in_force_us(10_000, Some(9_999)), 10_000);
        assert_eq!(settle_in_force_us(10_000, Some(10_000)), 10_000);
        assert_eq!(settle_in_force_us(10_000, Some(10_001)), 10_001);
        assert_eq!(build_settle_in_force_us(10_000), 10_000, "this build: the bias settle unknown (HIS-12)");
        let t = |t_rf_off_us: u32| Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: RfGoneBy::Guard { t_rf_off_us } };
        // t_settle the longer: the bound as before.
        assert!(t(87_750).within_key_latency_with(Some(5_000)) && !t(87_751).within_key_latency_with(Some(5_000)));
        // The bias settle the longer: it takes t_settle's place; at the bound, one below, one above.
        assert!(t(67_750).within_key_latency_with(Some(30_000)));
        assert!(t(67_749).within_key_latency_with(Some(30_000)));
        assert!(!t(67_751).within_key_latency_with(Some(30_000)));
        assert!(t(87_750).within_key_latency(), "this build: unchanged while the bias settle is unknown");
        // 0153: the budget is B10.5's 98.75 ms less t_step.
        assert_eq!((KEY_LATENCY_BOUND_US, T_STEP_US, KEY_BUDGET_US), (98_750, 1_000, 97_750));
    }

    #[test]
    fn an_edge_waiting_on_an_unkey_is_bounded_t_step_more_from_the_later_of_the_edge_and_the_unkey_0153() {
        // 0153 (a), spec a3714140: A3.9a item 3's bound for an edge that waits on an unkey (what
        // it follows still keyed, or RF going) is t_rf_off + t_step + t_settle from the later of
        // the edge and the unkey; every other edge keeps t_rf_off + t_settle from the edge.
        // RF held above P_rf_off throughout, so no edge keys and each meets its bound.
        let t = Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 20_000 } };
        assert_eq!((t.wait_bound_us(), t.wait_bound_after_unkey_us()), (30_000, 31_000));
        let held = |r: &mut Relays, b: u64| {
            assert_eq!(r.wait.map(|w| w.bound_us), Some(b));
            assert_eq!(r.poll(b - 1, Some(5_000)), None, "waiting 1 us before {b}");
            assert_eq!(r.poll(b, Some(5_000)), Some(Outcome::Refused(Refusal::Bound)), "refused at {b}");
        };
        let keyed = || {
            let mut r = Relays::new(t, RX);
            r.edge(Source::Ptt, TX, 0, None);
            assert_eq!(r.poll(10_000, None), Some(Outcome::Key));
            r
        };
        // An edge while keyed (a keyed retune's next key), the unkey 5 ms after it: from the unkey.
        let mut r = keyed();
        assert_eq!(r.edge(Source::Ptt, TX2, 20_000, Some(5_000)), Outcome::Wait);
        assert_eq!(r.wait.map(|w| w.bound_us), Some(20_000 + 31_000), "keyed: t_step from the edge until the unkey comes");
        r.unkey(25_000);
        held(&mut r, 25_000 + 31_000);
        // An edge while RF is going, 2 ms after the unkey: from the edge.
        let mut r = keyed();
        r.unkey(10_000);
        assert_eq!(r.edge(Source::Ptt, TX2, 12_000, Some(5_000)), Outcome::Wait);
        held(&mut r, 12_000 + 31_000);
        // An edge after RF gone waits on no unkey: t_rf_off + t_settle from it, no t_step. (From
        // RX with the relays never re-commandable, so it waits to its bound.)
        let mut r = Relays::new(Timing { recommand_before_settled: false, ..t }, RX);
        r.rx_changed(RX2, 49_000, None);
        assert_eq!(r.edge(Source::Ptt, TX2, 50_000, None), Outcome::Wait);
        assert_eq!(r.wait.map(|w| w.bound_us), Some(50_000 + 30_000));
    }

    #[test]
    fn t_rf_off_comes_from_p_rf_3_in_both_modes_bounds_the_wait_and_the_key_latency_0116() {
        // Threshold mode: the measured decay bound bounds an edge waiting after an unkey, while RF
        // gone is still the threshold alone.
        let t = Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 20_000 } };
        assert_eq!((t.t_rf_off_us(), t.wait_bound_us()), (20_000, 30_000));
        let mut r = Relays::new(t, TX);
        r.edge(Source::Ptt, TX, 0, None);
        r.unkey(1_000);
        // A re-key edge to another entry 1 ms later, RF decaying: it waits on the unkey (bound
        // 2 000 + 30 000 + t_step 1 000; 0153).
        assert_eq!(r.edge(Source::Ptt, TX2, 2_000, Some(5_000)), Outcome::Wait);
        // RF below P_rf_off at 15 000: TX2 commanded, keyed at 25 000, inside the bound.
        assert_eq!(r.poll(14_999, Some(100)), None);
        assert_eq!(r.state(), TX, "at P_rf_off: not gone, though the decay bound has not passed");
        assert_eq!(r.poll(15_000, Some(99)), None);
        assert_eq!(r.state(), TX2);
        assert_eq!(r.poll(25_000, Some(0)), Some(Outcome::Key));
        // RF that decays past the bound: the edge is refused at 33 000, not latched.
        let mut r = Relays::new(t, TX);
        r.edge(Source::Ptt, TX, 0, None);
        r.unkey(1_000);
        r.edge(Source::Ptt, TX2, 2_000, Some(5_000));
        assert_eq!(r.poll(32_999, Some(150)), None);
        assert_eq!(r.poll(33_000, Some(150)), Some(Outcome::Refused(Refusal::Bound)));
        // The 97.75 ms check takes t_rf_off from either mode.
        let at = |rf_gone| Timing { t_settle_us: 47_750, recommand_before_settled: true, rf_gone };
        assert!(at(RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 50_000 }).within_key_latency());
        assert!(!at(RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 50_001 }).within_key_latency());
        assert!(at(RfGoneBy::Guard { t_rf_off_us: 50_000 }).within_key_latency());
        assert!(!at(RfGoneBy::Guard { t_rf_off_us: 50_001 }).within_key_latency());
    }

    #[test]
    fn a_key_on_the_state_in_use_keys_at_once_another_waits_exactly_t_settle_item_2() {
        let mut r = Relays::new(guard(), TX);
        assert_eq!(r.edge(Source::Ptt, TX, 0, None), Outcome::Key, "no relay moves");
        let mut r = Relays::new(guard(), RX);
        assert_eq!(r.edge(Source::Ptt, TX, 1_000, None), Outcome::Wait);
        assert_eq!(r.state(), TX, "switched while unkeyed");
        assert_eq!(r.poll(10_999, None), None, "1 µs before t_settle");
        assert_eq!(r.poll(11_000, None), Some(Outcome::Key), "at t_settle");
    }

    #[test]
    fn the_wait_is_bounded_by_t_rf_off_plus_t_settle_from_the_edge_item_3() {
        // Re-command not allowed: a second change must wait for the first to settle, so the
        // switch to TX after a just-commanded RX change ends past the bound.
        let t = Timing { recommand_before_settled: false, ..guard() };
        let mut r = Relays::new(t, RX);
        r.rx_changed(RX2, 0, None);
        assert_eq!(r.edge(Source::Ptt, TX, 1_000, None), Outcome::Wait);
        assert_eq!(t.wait_bound_us(), 15_000);
        // RX2 settles at 10 000, TX commanded then, settles at 20 000; the bound is 16 000.
        assert_eq!(r.poll(10_000, None), None);
        assert_eq!(r.state(), TX);
        assert_eq!(r.poll(15_999, None), None);
        assert_eq!(r.poll(16_000, None), Some(Outcome::Refused(Refusal::Bound)), "not latched");
        assert!(!r.waiting());
    }

    #[test]
    fn during_the_wait_another_tx_state_refuses_an_rx_change_is_deferred_another_source_is_refused() {
        let mut r = Relays::new(guard(), RX);
        assert_eq!(r.edge(Source::Ptt, TX, 0, None), Outcome::Wait);
        assert_eq!(r.edge(Source::Cwx, TX, 1, None), Outcome::Refused(Refusal::KeyedByOther));
        r.rx_changed(RX2, 2, None);
        assert_eq!(r.state(), TX, "a receive change alone is deferred");
        assert_eq!(r.tx_state_changed(TX), None, "the same state: no change");
        assert_eq!(r.poll(10_000, None), Some(Outcome::Key));
        // A further TX state change during a wait refuses it.
        let mut r = Relays::new(guard(), RX);
        r.edge(Source::Ptt, TX, 0, None);
        assert_eq!(r.tx_state_changed(TX2), Some(Outcome::Refused(Refusal::PathChanged)));
        assert!(!r.waiting());
    }

    #[test]
    fn no_relay_moves_until_rf_is_gone_by_the_guard_time_item_1() {
        let mut r = Relays::new(guard(), TX);
        assert_eq!(r.edge(Source::Ptt, TX, 0, None), Outcome::Key);
        r.rx_changed(RX2, 100, None);
        assert_eq!(r.state(), TX, "deferred while keyed");
        r.unkey(1_000);
        r.back_to_rx(5_999, None);
        r.poll(5_999, None);
        assert_eq!(r.state(), TX, "RF not gone before t_rf_off");
        r.poll(6_000, None);
        r.back_to_rx(6_000, None);
        assert_eq!(r.state(), RX2, "then the deferred receive state");
    }

    #[test]
    fn an_edge_right_after_an_unkey_goes_straight_to_tx_without_completing_the_return_item_3a() {
        let mut r = Relays::new(guard(), TX);
        r.edge(Source::Ptt, TX, 0, None);
        r.rx_changed(RX2, 100, None);
        r.unkey(1_000);
        // An edge for another entry while RF is going: it waits; no relay moves before RF gone.
        assert_eq!(r.edge(Source::Ptt, TX2, 2_000, None), Outcome::Wait);
        assert_eq!(r.state(), TX, "RF still going");
        assert_eq!(r.poll(6_000, None), None, "RF gone: TX2 commanded now");
        assert_eq!(r.state(), TX2, "straight to TX2, the receive state stays deferred");
        // One t_settle from that command, inside the bound 2 000 + 15 000.
        assert_eq!(r.poll(15_999, None), None);
        assert_eq!(r.poll(16_000, None), Some(Outcome::Key));
    }

    #[test]
    fn by_threshold_rf_gone_is_forward_power_below_p_rf_off_and_at_2_s_still_above_is_rf_not_keyed_item_1a() {
        let t = Timing { rf_gone: RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 7_000 }, ..guard() };
        assert_eq!(t.wait_bound_us(), 17_000, "threshold mode: t_rf_off is the measured decay bound (0116)");
        let mut r = Relays::new(t, TX);
        r.edge(Source::Ptt, TX, 0, None);
        r.rx_changed(RX2, 1, None);
        r.unkey(1_000);
        r.poll(5_000, Some(100));
        r.back_to_rx(5_000, Some(100));
        assert_eq!(r.state(), TX, "at P_rf_off: not gone");
        assert!(!r.rf_not_keyed_at_bound(2_000_999, Some(5_000)), "before the bound");
        assert!(r.rf_not_keyed_at_bound(2_001_000, Some(100)), "at the bound, at P_rf_off: RF_NOT_KEYED");
        assert!(!r.rf_not_keyed_at_bound(2_001_000, None), "no reading: the hardware measures none");
        r.poll(2_001_000, Some(99));
        r.back_to_rx(2_001_000, Some(99));
        assert_eq!(r.state(), RX2, "the relays move as soon as RF is gone");
        assert!(!r.rf_not_keyed_at_bound(2_001_000, Some(99)));
    }
}
