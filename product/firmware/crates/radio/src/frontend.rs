// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The RX front end on level 1 (0101 (a)): the step attenuator from High Priority byte
//! 1443, honoured to the nearest step once P-RF-4 is set, and the register group 6 (`RX_PREAMP`,
//! `FRONTEND_STATE`). Until P-RF-4 is set, byte 1443 stays ignored and group 6 is absent (record
//! `regmap_groups` bit 6 = 0); the P-RF-4 placeholder holds (preamplifier off).
//!
//! Both are RF-path changes of A3.9: byte 1443 deferred while keyed (Table B7-2 note), applied
//! right after the unkey; `RX_PREAMP` refused with `KEYED` while keyed (the register map, through
//! `KeyPath::rf_path_change`). Both are RX-side settings for A3.6 and B5.4: kept for the same host
//! and at a takeover, the P-RF-5 defaults at power-on and when another host starts.

/// P-RF-4 (Annex P; HIS-07): the attenuator steps, dB, ascending. The SPI1 chain B bits that set
/// them are the board's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RfSteps {
    pub steps_db: &'static [u8],
}

/// P-RF-4 of this build: pending. Until it is set, byte 1443 is ignored and group 6 is absent.
#[cfg(not(feature = "emu-keys"))]
pub const P_RF_4: Option<RfSteps> = None;
/// The emulator keying build (0129 (a)): SIMULATED, the reference model's steps 0, 10, 20 dB
/// (tb/v1.1 7e7ea26, refmodel FE_STEPS_DB; HIS-07 gives the real ones). Never a release.
#[cfg(feature = "emu-keys")]
pub const P_RF_4: Option<RfSteps> = Some(RfSteps { steps_db: &[0, 10, 20] });

/// The step nearest to `req_db`; the higher attenuation on a tie (0101 point 1).
pub fn nearest_step(steps: &[u8], req_db: u8) -> Option<u8> {
    steps.iter().copied().min_by_key(|&s| (s.abs_diff(req_db), core::cmp::Reverse(s)))
}

/// `FRONTEND_STATE` bit 8: the preamplifier is on.
pub const PREAMP_ON: u32 = 1 << 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontEnd {
    params: Option<RfSteps>,
    /// The attenuation applied, dB.
    atten_db: u8,
    preamp: bool,
    /// A byte 1443 that came while keyed: applied after the unkey.
    pending_db: Option<u8>,
}

impl FrontEnd {
    pub const fn new(params: Option<RfSteps>) -> Self {
        let mut f = FrontEnd { params, atten_db: 0, preamp: false, pending_db: None };
        f.defaults();
        f
    }

    /// The P-RF-5 defaults (pending: the preamplifier off and the first attenuator step).
    const fn defaults(&mut self) {
        self.preamp = false;
        self.pending_db = None;
        self.atten_db = match self.params {
            Some(p) if !p.steps_db.is_empty() => p.steps_db[0],
            _ => 0,
        };
    }

    /// Group 6 is present (record `regmap_groups` bit 6).
    pub const fn present(&self) -> bool {
        self.params.is_some()
    }

    /// High Priority byte 1443 of the owner's packet while the session runs. Ignored until P-RF-4
    /// is set; deferred while keyed. True if the applied attenuation changed.
    pub fn on_byte_1443(&mut self, req_db: u8, keyed: bool) -> bool {
        let Some(p) = self.params else { return false };
        let Some(db) = nearest_step(p.steps_db, req_db) else { return false };
        if keyed {
            self.pending_db = (db != self.atten_db).then_some(db);
            return false;
        }
        self.pending_db = None;
        let changed = db != self.atten_db;
        self.atten_db = db;
        changed
    }

    /// The owner's High Priority packet while the session runs: its byte 1443, if the packet
    /// holds it (a short packet changes nothing; B11.3 discards it whole). True if the applied
    /// attenuation changed.
    pub fn on_packet(&mut self, p: &[u8], keyed: bool) -> bool {
        match p.get(1443) {
            Some(&db) => self.on_byte_1443(db, keyed),
            None => false,
        }
    }

    /// The owner's High Priority packet while keyed or not, with the RF-path rule of Table B7-2
    /// byte 1443 (A3.9, A3.4d; 0101): a new attenuator step while keyed is an RF-path change, so
    /// `end_hang` asks the key path for it first (`KeyPath::rf_path_change`). In a gap between
    /// CW elements that ends the hang delay (`TX_STATE` unkey reason 6, `Ok`) and the step
    /// applies at once; otherwise (`Err`, an element on or another source keyed) it is deferred
    /// to the unkey. A packet that repeats the step already applied or already waiting is no
    /// change. Ignored until P-RF-4 is set. True if the applied attenuation changed.
    pub fn on_packet_rf<E>(&mut self, p: &[u8], keyed: bool, end_hang: impl FnOnce() -> Result<(), E>) -> bool {
        let (Some(&req), Some(params)) = (p.get(1443), self.params) else { return false };
        let Some(db) = nearest_step(params.steps_db, req) else { return false };
        let keyed = if keyed && db != self.pending_db.unwrap_or(self.atten_db) { end_hang().is_err() } else { keyed };
        self.on_byte_1443(req, keyed)
    }

    /// Call when unkeyed: a deferred attenuation applies. True if it changed.
    pub fn unkeyed(&mut self) -> bool {
        match self.pending_db.take() {
            Some(db) if db != self.atten_db => {
                self.atten_db = db;
                true
            }
            _ => false,
        }
    }

    /// `RX_PREAMP` in force (0 off, 1 on).
    pub const fn preamp(&self) -> u32 {
        self.preamp as u32
    }

    /// Set the preamplifier (the register map has checked the value and the key state).
    pub fn set_preamp(&mut self, on: bool) {
        self.preamp = on;
    }

    /// `FRONTEND_STATE`: [7:0] attenuation applied, dB; bit 8 preamplifier on.
    pub const fn state(&self) -> u32 {
        self.atten_db as u32 | if self.preamp { PREAMP_ON } else { 0 }
    }

    /// A session starts: kept for the same host and at a takeover; the defaults for another host.
    pub fn session_start(&mut self, same_host: bool, takeover: bool) {
        if !same_host && !takeover {
            self.defaults();
        }
    }
}

/// One owner High Priority packet to the front end and the key path (p2.rs), in A3.9a item 3's
/// order: byte 1443, a field that arrives with the request, applies first, then the request edge.
/// A new step while keyed, while an edge waits for the relays, or while a key is under way on the
/// board (the TX core holds the transmission; fw-m2's K1 on 05dc5121) is an RF-path change
/// (`KeyPath::rf_path_change`): in the wait it refuses the waiting edge and applies, and a key
/// under way is given up (the board unkeys at once) and the step applies. Returns
/// whether `TX_STATE` changed and whether the applied attenuation changed.
pub fn high_priority<K: g7250_safety::keypath::Keyer>(
    fe: &mut FrontEnd,
    key: &mut g7250_safety::keypath::KeyPath,
    p: &[u8],
    now: u64,
    tx: &mut g7250_safety::tx::TxCore,
    ctx: &g7250_safety::tx::KeyContext,
    rf: &mut K,
) -> (bool, bool) {
    let busy = key.keyed().is_some() || key.relay_wait().is_some() || tx.keyed().is_some();
    let fe_changed = fe.on_packet_rf(p, busy, || key.rf_path_change(tx, rf));
    let tx_changed = key.on_high_priority(g7250_safety::keypath::Requests::parse(p), now, tx, ctx, rf);
    (tx_changed, fe_changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_1443_with_the_edge_applies_first_and_one_during_the_relay_wait_refuses_the_edge_a3_9a_item_3() {
        use g7250_safety::keypath::{KeyPath, Keyer};
        use g7250_safety::relays::{PathState, Relays, RfGoneBy, Timing};
        use g7250_safety::tx::{ARM_MAGIC, ArmContext, KeyContext, KeyPermit, Measured, RfActuator, Source, TxCore};
        struct Rf;
        impl RfActuator for Rf {
            fn unkey(&mut self) {}
        }
        impl Keyer for Rf {
            fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let setup = || {
            let m = Measured { bias_words: Some([0; 3]), drive_map: Some(()), power_detector: Some(()), swr_limits: Some(()), temperature: Some(()), supply: Some(()), rf_off: Some(()), tr_timing: Some(()), underrun_ms: Some(50), reset_ram_kept: Some(()), atu: None };
            let mut tx = TxCore::new(1, &m);
            let v = tx.token() ^ ARM_MAGIC;
            tx.write_tx_arm(v, &ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }, &mut Rf);
            let mut k = KeyPath::new();
            k.set_closed_bands(0);
            k.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
            k.pa_enable(true, &mut tx, &mut Rf);
            let t = Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Guard { t_rf_off_us: 5_000 } };
            k.set_relays(Some(Relays::new(t, PathState::Rx(0))));
            (tx, k, FrontEnd::new(Some(STEPS)))
        };
        let ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let pkt = |seq: u32, ptt: bool, atten: u8| {
            let mut p = std::vec![0u8; 1444];
            p[..4].copy_from_slice(&seq.to_be_bytes());
            p[4] = 1 | (ptt as u8) << 1;
            p[329..333].copy_from_slice(&(((14_100_000u64 << 32) / 122_880_000) as u32).to_be_bytes());
            p[1443] = atten;
            p
        };
        // The step and the edge in one packet: the step applies first, the edge waits and keys.
        let (mut tx, mut k, mut fe) = setup();
        let (_, changed) = high_priority(&mut fe, &mut k, &pkt(1, true, 20), 0, &mut tx, &ctx, &mut Rf);
        assert!(changed && fe.state() & 0xFF == 20);
        assert_eq!(k.relay_wait(), Some(Source::Ptt), "the edge waits, not refused by its own packet");
        k.poll_relays(10, &mut tx, &ctx, &mut Rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // A new step in a later packet during the wait: a further change, so the waiting edge is
        // refused (not latched) and the step applies.
        let (mut tx, mut k, mut fe) = setup();
        high_priority(&mut fe, &mut k, &pkt(1, true, 0), 0, &mut tx, &ctx, &mut Rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt));
        let (_, changed) = high_priority(&mut fe, &mut k, &pkt(2, true, 10), 1, &mut tx, &ctx, &mut Rf);
        assert!(changed && fe.state() & 0xFF == 10, "applied");
        assert_eq!((k.relay_wait(), k.keyed()), (None, None), "the waiting edge refused");
        k.poll_relays(10, &mut tx, &ctx, &mut Rf);
        assert_eq!(k.keyed(), None, "not latched");
        // The same step repeated during the wait is no change: the edge keeps waiting.
        let (mut tx, mut k, mut fe) = setup();
        high_priority(&mut fe, &mut k, &pkt(1, true, 10), 0, &mut tx, &ctx, &mut Rf);
        high_priority(&mut fe, &mut k, &pkt(2, true, 10), 1, &mut tx, &ctx, &mut Rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt));
    }

    #[test]
    fn byte_1443_during_a_key_under_way_gives_the_key_up_and_applies_k1() {
        // fw-m2's K1 on 05dc5121: a key under way on the board (KeyPath's source and relay wait
        // both None, the TX core holding the transmission) counts as keyed here as a waiting edge
        // does: a new step is an RF-path change, the board unkeys at once, the step applies.
        use g7250_safety::keypath::{KeyPath, Keyer};
        use g7250_safety::tx::{ARM_MAGIC, ArmContext, KeyContext, KeyPermit, Measured, RfActuator, TxCore};
        #[derive(Default)]
        struct Rf {
            unkeys: u32,
        }
        impl RfActuator for Rf {
            fn unkey(&mut self) {
                self.unkeys += 1;
            }
        }
        impl Keyer for Rf {
            fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
                false
            }
            fn key_pending(&self) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let m = Measured { bias_words: Some([0; 3]), drive_map: Some(()), power_detector: Some(()), swr_limits: Some(()), temperature: Some(()), supply: Some(()), rf_off: Some(()), tr_timing: Some(()), underrun_ms: Some(50), reset_ram_kept: Some(()), atu: None };
        let mut rf = Rf::default();
        let mut tx = TxCore::new(1, &m);
        let v = tx.token() ^ ARM_MAGIC;
        tx.write_tx_arm(v, &ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }, &mut rf);
        let mut k = KeyPath::new();
        k.set_closed_bands(0);
        k.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
        k.pa_enable(true, &mut tx, &mut rf);
        let mut fe = FrontEnd::new(Some(STEPS));
        let ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let pkt = |seq: u32, atten: u8| {
            let mut p = std::vec![0u8; 1444];
            p[..4].copy_from_slice(&seq.to_be_bytes());
            p[4] = 1 | 1 << 1;
            p[329..333].copy_from_slice(&(((14_100_000u64 << 32) / 122_880_000) as u32).to_be_bytes());
            p[1443] = atten;
            p
        };
        high_priority(&mut fe, &mut k, &pkt(1, 0), 0, &mut tx, &ctx, &mut rf);
        assert!(k.keyed().is_none() && k.relay_wait().is_none() && tx.keyed().is_some(), "a key under way");
        let before = rf.unkeys;
        let (_, changed) = high_priority(&mut fe, &mut k, &pkt(2, 10), 1, &mut tx, &ctx, &mut rf);
        assert!(changed && fe.state() & 0xFF == 10, "the step applies");
        assert!(rf.unkeys > before, "the board unkeyed at once");
        assert!(tx.keyed().is_none(), "the key given up");
    }

    const STEPS: RfSteps = RfSteps { steps_db: &[0, 10, 20] };

    #[test]
    fn byte_1443_goes_to_the_nearest_step_the_higher_on_a_tie_0101() {
        assert_eq!(nearest_step(STEPS.steps_db, 12), Some(10));
        assert_eq!(nearest_step(STEPS.steps_db, 15), Some(20), "a tie: the higher attenuation");
        assert_eq!(nearest_step(STEPS.steps_db, 31), Some(20));
        assert_eq!(nearest_step(STEPS.steps_db, 0), Some(0));
        let mut f = FrontEnd::new(Some(STEPS));
        assert!(f.on_byte_1443(12, false));
        assert_eq!(f.state(), 10);
        assert!(f.on_byte_1443(15, false));
        assert_eq!(f.state(), 20);
    }

    #[test]
    fn a_change_while_keyed_applies_after_the_unkey_0101() {
        let mut f = FrontEnd::new(Some(STEPS));
        assert!(!f.on_byte_1443(12, true));
        assert_eq!(f.state(), 0, "deferred while keyed");
        assert!(f.unkeyed());
        assert_eq!(f.state(), 10);
        assert!(!f.unkeyed());
        // A later packet while keyed replaces the deferred value; one back to the applied value
        // clears it.
        f.on_byte_1443(20, true);
        f.on_byte_1443(10, true);
        assert!(!f.unkeyed());
        assert_eq!(f.state(), 10);
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn before_p_rf_4_byte_1443_is_ignored_and_group_6_absent_0101() {
        let mut f = FrontEnd::new(P_RF_4);
        assert!(!f.present());
        assert!(!f.on_byte_1443(20, false));
        assert_eq!(f.state(), 0);
    }

    #[test]
    fn rx_side_settings_kept_for_the_same_host_defaults_for_another_0101() {
        let mut f = FrontEnd::new(Some(STEPS));
        f.on_byte_1443(20, false);
        f.set_preamp(true);
        f.session_start(true, false);
        f.session_start(false, true);
        assert_eq!(f.state(), 20 | PREAMP_ON);
        f.session_start(false, false);
        assert_eq!(f.state(), 0);
    }

    #[test]
    fn a_short_packet_changes_nothing_and_never_panics_0101() {
        // fw review H1: the byte is read with get; packets of 0, 5, 346 and 1443 bytes leave the
        // front end as it is; a whole packet applies it.
        let mut f = FrontEnd::new(Some(STEPS));
        for n in [0usize, 5, 346, 1443] {
            let p = std::vec![20u8; n];
            assert!(!f.on_packet(&p, false), "{n} bytes");
            assert_eq!(f.state(), 0);
        }
        let mut p = std::vec![0u8; 1444];
        p[1443] = 20;
        assert!(f.on_packet(&p, false));
        assert_eq!(f.state(), 20);
    }

    #[test]
    fn byte_1443_is_read_from_the_wire_once_p_rf_4_is_set_0101() {
        // fw review H2: the net loop reads HP_BYTES_USED bytes and the tail byte (HP_TAIL) and
        // zero-fills the rest; once P-RF-4 is set the tail must be byte 1443, or every packet would
        // command the 0 dB step.
        assert!(P_RF_4.is_none() || crate::session::HP_TAIL == Some(1443));
        let mut wire = std::vec![0u8; 1444];
        wire[1443] = 20;
        let mut read = wire.clone();
        read[crate::session::HP_BYTES_USED.min(1444)..].fill(0);
        if let Some(t) = crate::session::HP_TAIL {
            read[t] = wire[t];
        }
        let mut f = FrontEnd::new(P_RF_4);
        f.on_packet(&read, false);
        assert_eq!(f.state() & 0xFF, if P_RF_4.is_some() { nearest_step(P_RF_4.unwrap().steps_db, 20).unwrap() as u32 } else { 0 });
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn byte_1443_in_a_cw_gap_ends_the_hang_delay_and_applies_while_an_element_defers_it_b7_2() {
        // Table B7-2 byte 1443 (0101; A3.9, A3.4d; PLAN 22): an RF-path change, deferred while
        // keyed, and in a gap between CW elements it ends the hang delay (reason 6). The key
        // path's answer is KeyPath::rf_path_change (keypath.rs test ..._0099); here its answer.
        let mut hp = std::vec![0u8; 1444];
        let mut f = FrontEnd::new(Some(STEPS));
        let mut asked = 0;
        // Unkeyed: applied, the key path not asked.
        hp[1443] = 10;
        assert!(f.on_packet_rf(&hp, false, || -> Result<(), ()> { asked += 1; Ok(()) }));
        assert_eq!((f.state(), asked), (10, 0));
        // Keyed, an element on: the key path refuses (KEYED): deferred.
        hp[1443] = 20;
        assert!(!f.on_packet_rf(&hp, true, || -> Result<(), ()> { asked += 1; Err(()) }));
        assert_eq!((f.state(), asked), (10, 1));
        // The same step again in the next packets: no new change, the key path not asked again.
        assert!(!f.on_packet_rf(&hp, true, || -> Result<(), ()> { asked += 1; Ok(()) }));
        assert_eq!(asked, 1, "a repeat of the waiting step is no change");
        assert!(f.unkeyed(), "applied at the unkey");
        assert_eq!(f.state(), 20);
        // In a CW gap: a new step ends the hang delay (the key path unkeys) and applies at once.
        hp[1443] = 0;
        assert!(f.on_packet_rf(&hp, true, || -> Result<(), ()> { asked += 1; Ok(()) }));
        assert_eq!((f.state(), asked), (0, 2));
        assert!(!f.unkeyed(), "nothing deferred");
        // The step in force repeated while keyed: no change, nothing asked.
        assert!(!f.on_packet_rf(&hp, true, || -> Result<(), ()> { asked += 1; Ok(()) }));
        assert_eq!(asked, 2);
        // Before P-RF-4: ignored, nothing asked, no hang delay ended.
        let mut g = FrontEnd::new(P_RF_4);
        hp[1443] = 20;
        assert!(!g.on_packet_rf(&hp, true, || -> Result<(), ()> { asked += 1; Ok(()) }));
        assert_eq!(asked, 2);
    }
}
