// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The board wiring of a measurement build (0105, 0112; accepted 5 Dec): only with the app feature
//! `measurement`, never in a release build (the module is not compiled there, and build.sh's
//! check-no-test-text.py forbids its log text in a product image).
//!
//! - The operator's flag (SET_MEASUREMENT_FLAG, held by the management server) goes to the TX core
//!   (the arm without a calibration set) and to the key path: the drive cap before P-PWR-1, the
//!   provisional limits, and the power cap as a C-3 power limit on every band (0105 item 4).
//! - A session end or a fault entry clears the TX core's flag (TxCore::drop); the server's copy
//!   and the key path follow at the next pass.
//! - The bias under the flag is P-PWR-5 of the stored set, complete or not (0112).

use core::cell::Cell;
use cortex_m::interrupt::{Mutex, free};
use g7250_radio::mgmt::Server;

/// P-PWR-5 of the stored calibration set (0112), set at start and after every calibration write.
static SET_BIAS: Mutex<Cell<Option<[u16; 3]>>> = Mutex::new(Cell::new(None));

/// The stored set changed (P2::calibration_changed).
pub fn set_bias_of_set(set: &[u8]) {
    free(|cs| SET_BIAS.borrow(cs).set(g7250_radio::calset::p_pwr_5_of_set(set)));
}

/// P-PWR-5 of the stored set, for the key context (KeyContext::set_bias).
pub fn set_bias() -> Option<[u16; 3]> {
    free(|cs| SET_BIAS.borrow(cs).get())
}

/// Bring the TX core and the key path in line with the server's flag: after every management
/// request and every pass of the net loop. `config` is the stored configuration (the band limits
/// the power cap tightens).
pub fn sync(p2: &mut crate::p2::P2, server: &mut Server<g7250_board::logmem::Mem>, config: &[u8]) {
    // 0127 (a): the ATU latches were written (RF_PATH_TEST, 5 bytes): every arm NOT_CALIBRATED
    // and ATU_STATE 5 until the next start (TxCore's flag, RAM only).
    if server.atu_latches_written() && !p2.tx.atu_latches_dirty() {
        p2.tx.atu_latches_written();
        g7250_board::println!("app: ATU latches written: no arm until the next start");
    }
    // The TX core dropped the flag (a session end or a fault entry): so does everything else.
    if p2.key.measurement().is_some() && !p2.tx.measurement_active() {
        server.clear_measurement();
        p2.key.set_measurement(None);
        p2.key.set_band_limits(g7250_radio::mgmt::write::key_band_limits(config, None));
        p2.key.set_closed_bands(g7250_radio::mgmt::write::closed_bands(config, None)); // 0084: 50 MHz closed again
        p2.measurement_flag_cleared(); // 0124 (a): the DUC FIFO emptied
        g7250_board::println!("app: measurement flag cleared (session end or fault)");
        return;
    }
    let cap = server.measurement_cap();
    let flag = (cap != 0).then(|| (cap, server.measurement_drive_cap()));
    if flag == p2.key.measurement() {
        return;
    }
    p2.tx.set_measurement(flag.is_some());
    p2.key.set_measurement(flag);
    if flag.is_none() {
        p2.measurement_flag_cleared(); // 0124 (a): cleared by command, the DUC FIFO emptied
    }
    // The power cap as a persistent C-3 power limit on every band (0105 item 4; key_band_limits).
    p2.key.set_band_limits(g7250_radio::mgmt::write::key_band_limits(config, flag));
    // 0128 (a): under the flag 50 MHz is not closed for its 0 W; cleared, it is (0084).
    p2.key.set_closed_bands(g7250_radio::mgmt::write::closed_bands(config, flag));
}
