// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Shared by the integration tests: the one place that builds a management context, so that a new
//! field of `mgmt::Ctx` needs one edit here, not one per test (fw-m2's cross-review, LOW 4).

use g7250_proto::mgmt::payload::Identify;
use g7250_radio::mgmt::{Ctx, Updater};

/// The radio's own address in the tests, and its netmask.
pub const OWN_IP: [u8; 4] = [192, 168, 1, 20];
pub const OWN_MASK: [u8; 4] = [255, 255, 255, 0];

/// A management context with the values the tests share: the address above, configuration
/// `[1, 1, 0]`, an empty 37-byte calibration set, no secret, no P2 session, not armed, C-3 not
/// lost, no P-RX-2 candidates. A test sets what it needs on top with struct update syntax:
/// `Ctx { secret: Some(&s), ..common::ctx(now, &id, &mut rng, &mut up) }`.
pub fn ctx<'a>(now_ms: u64, identify: &'a Identify<'a>, rng: &'a mut dyn FnMut(&mut [u8; 16]) -> bool, update: &'a mut dyn Updater) -> Ctx<'a> {
    Ctx {
        now_ms,
        own_ip: OWN_IP,
        own_mask: OWN_MASK,
        identify,
        config: &[1, 1, 0],
        calibration: &[0u8; 37],
        rng,
        secret: None,
        p2_session: false,
        armed: false,
        c3_lost: false,
        update,
        sensors_raw: &[],
        #[cfg(feature = "measurement")]
        rf_path: None,
        #[cfg(feature = "measurement")]
        in_fault: false,
        prx2_candidates: false,
        tick: None,
    }
}
