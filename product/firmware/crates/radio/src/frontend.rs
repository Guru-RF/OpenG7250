// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The RX front end on level 1 (proposed 0101 (a)): the step attenuator from High Priority byte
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
pub const P_RF_4: Option<RfSteps> = None;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
