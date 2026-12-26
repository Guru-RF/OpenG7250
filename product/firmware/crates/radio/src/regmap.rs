// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! G7250 register map on UDP 7250 (spec B8; Table B8-2; B11.5): register state, the write rules
//! of B8.4 and B8.5, `CAP_REQUEST` (B4.4) and packet encoding (B8.1).

use crate::record;
use g7250_safety::keypath::{AtuWrite, KeyPath, Keyer};
use g7250_safety::tx::{self, ArmContext, KeyContext, TxCore, WriteReject};

pub const PORT: u16 = 7250;
/// Largest packet: 4 + 6 × 240 = 1444 bytes (B8.1).
pub const MAX_PAIRS: usize = 240;
pub const MAX_LEN: usize = 4 + 6 * MAX_PAIRS;

pub mod addr {
    pub const CAP_REQUEST: u16 = 0x0100;
    pub const STREAM_STATUS: u16 = 0x0101;
    pub const LINK_STATUS: u16 = 0x0102;
    pub const WRITE_STATUS: u16 = 0x0103;
    pub const TX_ARM_TOKEN: u16 = 0x0200;
    pub const TX_ARM: u16 = 0x0201;
    pub const TX_ARM_STATE: u16 = 0x0202;
    pub const TX_STATE: u16 = 0x0203;
    pub const TX_MODE_CLASS: u16 = 0x0204;
    pub const KEYED_TIMEOUT: u16 = 0x0205;
    pub const WATCHDOG_STATE: u16 = 0x0206;
    pub const SAFETY_STATE: u16 = 0x0210;
    pub const FAULT_CODE: u16 = 0x0211;
    pub const FAULT_FLAGS: u16 = 0x0212;
    pub const FAULT_CLASS: u16 = 0x0213;
    pub const TRIP_COUNT: u16 = 0x0214;
    pub const FAULT_CLEAR: u16 = 0x0215;
    pub const LIMIT_STATUS: u16 = 0x0220;
    pub const LIMIT_INHIBIT: u16 = 0x0221;
    pub const LIMIT_TX_TIME: u16 = 0x0230;
    pub const LIMIT_FWD_POWER: u16 = 0x0231;
    pub const LIMIT_SWR: u16 = 0x0232;
    pub const LIMIT_PA_TEMP: u16 = 0x0233;
    pub const TLM_PA_TEMP0: u16 = 0x0300;
    pub const TLM_PA_TEMP3: u16 = 0x0303;
    pub const TLM_PA_CURRENT: u16 = 0x0304;
    pub const TLM_SUPPLY_CURRENT: u16 = 0x0305;
    pub const TLM_SWR: u16 = 0x0306;
    pub const SENSOR_VALID: u16 = 0x0307;
    pub const ATU_TUNE: u16 = 0x0400;
    pub const ATU_STATE: u16 = 0x0401;
    /// 0100: 0 bypass, 1 in line.
    pub const ATU_MODE: u16 = 0x0402;
    pub const ANT_STATE: u16 = 0x0500;
    /// 0099: the connector to use, 1 to record `antennas` [7:0].
    pub const ANT_SELECT: u16 = 0x0501;
    /// Group 6 (0101), present once P-RF-4 is set.
    pub const RX_PREAMP: u16 = 0x0600;
    pub const FRONTEND_STATE: u16 = 0x0601;
}
use addr::*;

/// Built-in maximum continuous TX time, ms (0007 Resolved 3; Table B8-2 `LIMIT_TX_TIME`).
pub const BUILTIN_TX_TIME_MS: u32 = 300_000;
/// Built-in forward power bound, mW PEP: 100 W ([G7250-MAN]; Table A3-2).
pub const BUILTIN_FWD_POWER_MW: u32 = 100_000;
/// `ATU_STATE` 5: unknown, until P-ATU-1 is set (B8.3 group 4; 0032).
pub const ATU_STATE_UNKNOWN: u32 = 5;

/// The antenna parameters (P-ANT-1; HIS-06): what `ANT_SELECT` needs from them (0099).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AntParams {
    /// The antenna at power-on and when another host starts the next session (B5.2).
    pub default: u8,
}

/// P-ANT-1 of this build: pending (Annex P). Until it is set, `ANT_SELECT` is read-only and 0.
#[cfg(not(feature = "emu-keys"))]
pub const P_ANT_1: Option<AntParams> = None;
/// The emulator keying build (0129 (a)): SIMULATED, the reference model's default antenna 1
/// (tb/v1.1 7e7ea26; HIS-06 gives the real one). Never a release.
#[cfg(feature = "emu-keys")]
pub const P_ANT_1: Option<AntParams> = Some(AntParams { default: 1 });

/// A parsed register pair.
pub type Pair = (u16, u32);

/// Iterate the pairs of a host packet: bytes 4.., trailing incomplete pair ignored, padding
/// pairs (address 0xFFFF, or 0x0000 with 0x00000000) skipped (B8.1).
pub fn pairs(p: &[u8]) -> impl Iterator<Item = Pair> + '_ {
    p.get(4..).unwrap_or(&[]).as_chunks::<6>().0.iter().filter_map(|c| {
        let a = u16::from_be_bytes([c[0], c[1]]);
        let v = u32::from_be_bytes([c[2], c[3], c[4], c[5]]);
        if a == 0xFFFF || (a == 0 && v == 0) { None } else { Some((a, v)) }
    })
}

/// Encode a register packet: sequence number, then the pairs (B8.1). Returns the length.
pub fn encode(seq: u32, pairs: &[Pair], out: &mut [u8; MAX_LEN]) -> usize {
    let n = pairs.len().min(MAX_PAIRS);
    out[0..4].copy_from_slice(&seq.to_be_bytes());
    for (i, (a, v)) in pairs[..n].iter().enumerate() {
        out[4 + 6 * i..6 + 6 * i].copy_from_slice(&a.to_be_bytes());
        out[6 + 6 * i..10 + 6 * i].copy_from_slice(&v.to_be_bytes());
    }
    4 + 6 * n
}

/// Answer to a host packet: pairs to send back, at most 240 (one packet).
pub struct Answer {
    pub pairs: heapless::Vec<Pair, MAX_PAIRS>,
    /// The packet held a `CAP_REQUEST` with the right value: the record is in `pairs`.
    pub record_sent: bool,
    /// At least one write was rejected with `NOT_OWNER` (caller applies the 1/100 ms limit).
    pub not_owner: bool,
    /// The arm state changed: push `TX_ARM_TOKEN`/`TX_ARM_STATE` to the owner.
    pub arm_changed: bool,
    /// An `ATU_TUNE` no-op: its answer also carries `ATU_STATE` (A3.9b item 1).
    pub atu_noop: bool,
}

/// Who wrote, and what the session looks like at that moment.
pub struct WriteCtx<'a, R: Keyer> {
    pub from_owner: bool,
    /// A firmware update is in progress (`BUSY` first, B8.4).
    pub busy: bool,
    pub tx: &'a mut TxCore,
    pub rf: &'a mut R,
    pub arm: ArmContext,
    pub key: KeyContext,
    /// The key path, for `ATU_TUNE` (A3.9b), and the time of the packet.
    pub path: &'a mut KeyPath,
    pub now: u64,
}

/// Sequence numbers of local port 7250, per destination (B2.7, "Port 7250 counters per
/// destination"; 0051): the session's counter for the owner's register destination, reset and
/// continued with the session (and continued towards an old owner by the takeover notices,
/// A2.4); and one counter for every answer to a host that is not the owner, which no session
/// event resets, only a reset of the radio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Port7250Seq {
    pub owner: u32,
    pub other: u32,
}

impl Port7250Seq {
    /// The next number for the owner's register destination.
    pub fn next_owner(&mut self) -> u32 {
        let n = self.owner;
        self.owner = n.wrapping_add(1);
        n
    }
    /// The next number for an answer to a host that is not the owner.
    pub fn next_other(&mut self) -> u32 {
        let n = self.other;
        self.other = n.wrapping_add(1);
        n
    }
    /// A stop, a takeover, a session start by another host, an address change (B2.7): the
    /// session's counter restarts; the non-owner counter does not.
    pub fn session_reset(&mut self) {
        self.owner = 0;
    }
}

/// Register state of the radio.
pub struct RegMap {
    pub record: [u32; record::LEN],
    pub stream_status: u32,
    pub link_status: u32,
    pub write_status: u32,
    reject_counter: u8,
    pub tx_mode_class: u8,
    pub keyed_timeout_ms: u32,
    /// General byte 38 bit [0] as last written; `None` before any General packet (B5.6).
    pub watchdog_written: Option<bool>,
    pub armed: bool,
    /// The fault state (A3.5): a copy of the radio's latch, set by the board each pass.
    pub faults: g7250_safety::fault::Faults,
    /// A `FAULT_CLEAR` accepted, for the board to clear its latch with the same judgement.
    pub fault_cleared: Option<FaultCleared>,
    pub trip_count: u32,
    /// `LIMIT_STATUS`, from the key path.
    pub limit_status: u32,
    /// `LIMIT_INHIBIT` (Table B8-2), from the key path's limits (limits.rs).
    pub limit_inhibit: u32,
    /// `TLM_*` and `SENSOR_VALID` (Table B8-2), from the sensors through P-SEN-1 (telemetry.rs).
    pub tlm: crate::telemetry::Registers,
    /// Session values of the `LIMIT_<name>` registers; 0 = back to the persistent value.
    pub limit_tx_time: u32,
    /// The persistent maximum continuous TX time, ms (C-3 tag 7, A1.6; A3.4 rule 1): the tier a
    /// session write of `LIMIT_TX_TIME` is checked against. [`BUILTIN_TX_TIME_MS`] until the
    /// stored configuration is applied ([`RegMap::set_persistent_tx_time`]).
    persistent_tx_time: u32,
    /// The persistent forward-power limit of each `tx_band` entry, mW (C-3 tag 8, at most the
    /// band's built-in value; A1.6; 0118): the built-in values until the stored configuration is
    /// applied ([`RegMap::set_persistent_fwd_power`]).
    persistent_fwd: [u32; record::TX_BANDS.len()],
    /// Session values of `LIMIT_SWR` (1000 × SWR) and `LIMIT_PA_TEMP` (m°C); 0 = back to the
    /// persistent value (B8.6).
    pub limit_swr: u32,
    pub limit_pa_temp: u32,
    /// The persistent S2 (1000 × SWR) and T3 (m°C): the build's P-PWR-2 value, tightened by C-3
    /// tags 9 and 10 ([`RegMap::set_persistent_s2_t3`]); `None` while the build holds no S2 and
    /// T3 (0094 (b)): the registers then read 0 and refuse writes with `NOT_CALIBRATED` (T-A3-03).
    persistent_s2: Option<u32>,
    persistent_t3: Option<u32>,
    /// The `tx_band` entry of the DUC0 frequency in force, as the key path had it at the last
    /// packet: the band whose limit in force the `LIMIT_FWD_POWER` answer carries (0118 point 3).
    fwd_band: Option<usize>,
    /// Where the measurement flag sets that band's built-in maximum aside (50 MHz, 0128 (a)), the
    /// key path's limit of it at the last packet, the flag's cap under any stored C-3 limit
    /// (`mgmt::write::key_band_limits`; spec 0e4cb997), in place of the persistent 0 W.
    fwd_opened: Option<u32>,
    pub limit_fwd_power: u32,
    pub tx_state: u32,
    /// `ATU_STATE` and `ATU_TUNE` in force, from the key path (A3.9b; 5 until P-ATU-1).
    pub atu_state: u32,
    pub atu_tune: u32,
    /// P-ANT-1, and the antenna in force (0099; 0 until P-ANT-1 is set). An RX-side setting.
    pub ant: Option<AntParams>,
    pub ant_select: u32,
    /// `ATU_MODE` in force, from the key path (0100; 0 until P-ATU-1).
    pub atu_mode: u32,
    /// The RX front end (0101): byte 1443 and group 6, once P-RF-4 is set.
    pub frontend: crate::frontend::FrontEnd,
}

/// An accepted `FAULT_CLEAR` (A3.5 "Clearing"): the value, the time, and which codes the register
/// map judged gone, so that the board's latch clears by the same judgement and not by a rule of
/// its own (a code judged gone here but not there would be answered cleared and come back).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaultCleared {
    pub value: u32,
    pub now_ms: u64,
    /// Bit n: code n's condition is gone.
    pub gone_mask: u32,
}

impl FaultCleared {
    /// Whether `code`'s condition was judged gone at the write.
    pub fn gone(&self, code: u8) -> bool {
        code < 32 && self.gone_mask & (1 << code) != 0
    }
}

/// How a session's end drops the arm (A3.2; Table A3-1): with a drop reason, or as a takeover,
/// which drops with `TAKEOVER` also while not armed (A2.4 step 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndDrop {
    Reason(tx::DropReason),
    Takeover,
}

/// The steps every session end takes on the arm, the key path and the session's registers: a
/// session's own end (stop, watchdog, takeover, link), an `UPDATE_BEGIN` (`MAINTENANCE`, A1.8)
/// and an address change (`SESSION_CHANGED`, B3.9; A1.11a). The arm drops with the reason (A3.2),
/// the TX core ends its session (a new token while not armed, T-A3-47), the key path drops its
/// arm and its session settings, and the session values of Table B8-2 return.
pub fn end_session(regs: &mut RegMap, tx: &mut TxCore, key: &mut KeyPath, drop: EndDrop, rf: &mut impl tx::RfActuator) {
    match drop {
        EndDrop::Takeover => tx.takeover(rf),
        EndDrop::Reason(r) => {
            let _ = tx.drop(r, rf);
        }
    }
    tx.session_end(rf);
    key.arm_dropped();
    key.session_end();
    regs.tx_state = key.tx_state();
    regs.session_end();
    regs.armed = false;
}

/// `LINK_STATUS` bit 17: a non-default P2 port was asked for and not honoured, latched until the
/// next session (B2.3; Table B8-2).
pub const LINK_PORT_NOT_HONOURED: u32 = 1 << 17;

impl RegMap {
    /// `LINK_STATUS` from the link (Table B8-2; B5.8): [15:0] the speed in Mbit/s (0 down, 10 or
    /// 100), bit 16 full duplex, bit 24 the session refusal (reason 1) on any link that is not
    /// up at 100 Mbit/s: one below it, and one down for any cause, the CH394 reset included
    /// (B5.8: "LINK_STATUS gives the speed and refusal reason 1"); bit 17 kept.
    pub fn set_link(&mut self, up: bool, mbit_100: bool, full_duplex: bool) {
        let speed: u32 = match (up, mbit_100) {
            (false, _) => 0,
            (true, true) => 100,
            (true, false) => 10,
        };
        let refusal = !(up && mbit_100) as u32;
        let kept = self.link_status & LINK_PORT_NOT_HONOURED;
        self.link_status = speed | ((full_duplex as u32) << 16) | kept | (refusal << 24);
    }

    /// A General packet of the session asks for a non-default G7250 port (B2.3; 0020 §13): bit 17
    /// is set until the next session. True if it was newly set (the caller logs it once).
    pub fn port_not_honoured(&mut self, asked: bool) -> bool {
        if !asked || self.link_status & LINK_PORT_NOT_HONOURED != 0 {
            return false;
        }
        self.link_status |= LINK_PORT_NOT_HONOURED;
        true
    }

    /// A session starts: bit 17 is cleared (latched until the next session, Table B8-2).
    pub fn link_session_start(&mut self) {
        self.link_status &= !LINK_PORT_NOT_HONOURED;
    }

    pub fn new(record: [u32; record::LEN]) -> Self {
        RegMap {
            record,
            // Before any session: DDC0, DUC0, microphone and wideband 9, run bit clear (Table B8-3;
            // B8-SS-d). The board computes it again at its first update.
            stream_status: crate::stream::register(9, 9, 9, 9),
            // A down link until the first link read: speed 0, refusal reason 1 (B5.8).
            link_status: 1 << 24,
            write_status: 0,
            reject_counter: 0,
            tx_mode_class: 0,
            keyed_timeout_ms: 500,
            watchdog_written: None,
            armed: false,
            faults: g7250_safety::fault::Faults::new(),
            fault_cleared: None,
            trip_count: 0,
            limit_status: 0,
            limit_inhibit: 0,
            tlm: crate::telemetry::Registers { pa_temp: 0, pa_current: 0, swr: 0, sensor_valid: 0 },
            limit_tx_time: 0,
            persistent_tx_time: BUILTIN_TX_TIME_MS,
            persistent_fwd: core::array::from_fn(|i| record::TX_BANDS[i].2 as u32 * 100),
            limit_swr: 0,
            limit_pa_temp: 0,
            persistent_s2: crate::calset::build_s2_t3().map(|(s2, _)| s2),
            persistent_t3: crate::calset::build_s2_t3().map(|(_, t3)| t3.max(0) as u32),
            fwd_band: None,
            fwd_opened: None,
            limit_fwd_power: 0,
            tx_state: 0,
            atu_state: ATU_STATE_UNKNOWN,
            atu_tune: 0,
            frontend: crate::frontend::FrontEnd::new(crate::frontend::P_RF_4),
            atu_mode: 0,
            ant: P_ANT_1,
            ant_select: P_ANT_1.map_or(0, |a| a.default as u32),
        }
    }

    /// A session starts (0099 point 4): the antenna is an RX-side setting, kept for the same host
    /// (a restart, B5.4) and at a takeover for the new owner (A2.4); when another host starts the
    /// next session, the default of P-ANT-1 (B5.2).
    pub fn session_start(&mut self, same_host: bool, takeover: bool) {
        if !same_host && !takeover {
            self.ant_select = self.ant.map_or(0, |a| a.default as u32);
        }
    }

    /// Session end: the session values return (A3.6; B10.3, B10.5; Table B8-2).
    pub fn session_end(&mut self) {
        self.tx_mode_class = 0;
        self.keyed_timeout_ms = 500;
        self.limit_tx_time = 0;
        self.limit_fwd_power = 0;
        self.limit_swr = 0;
        self.limit_pa_temp = 0;
        self.watchdog_written = None;
    }

    /// `WATCHDOG_STATE` (Table B8-2): bit 0 written, bit 1 effective, bit 2 no General yet.
    pub fn watchdog_state(&self) -> u32 {
        match self.watchdog_written {
            None => 0b110,
            Some(w) => (w as u32) | (((w || self.armed) as u32) << 1),
        }
    }

    /// Effective hardware timer (B5.6): written OR armed; enabled before any General packet.
    pub fn watchdog_effective(&self) -> bool {
        self.watchdog_written.is_none_or(|w| w || self.armed)
    }

    /// The maximum continuous TX time in force, ms: the strictest of the built-in, persistent
    /// and session values (A3.4 rule 1).
    pub fn tx_time_in_force(&self) -> u32 {
        let p = self.persistent_tx_time.min(BUILTIN_TX_TIME_MS);
        if self.limit_tx_time == 0 { p } else { self.limit_tx_time.min(p) }
    }

    /// The persistent maximum TX time changed (the stored configuration at start, or a
    /// `SET_CONFIG`; [`crate::record::max_tx_time_ms`]). A session value looser than the new
    /// persistent value is replaced by it (A3.4 rule 2; 0022 §6): it returns to the persistent
    /// value.
    pub fn set_persistent_tx_time(&mut self, ms: u32) {
        self.persistent_tx_time = ms.min(BUILTIN_TX_TIME_MS);
        if self.limit_tx_time > self.persistent_tx_time {
            self.limit_tx_time = 0;
        }
    }
    /// The forward-power limit in force on every band before each band's own tiers: the session
    /// value, or after 0 the loosest persistent value (0118 points 1 and 3). The key path takes
    /// the lower of it and the band's persistent value at a key (keypath `band_limit_mw`), so the
    /// limit in force stays per band (0118 point 2).
    pub fn fwd_power_in_force(&self) -> u32 {
        let loosest = self.fwd_loosest();
        if self.limit_fwd_power == 0 { loosest } else { self.limit_fwd_power.min(loosest) }
    }

    /// The loosest persistent forward-power limit of any band, never above the built-in value
    /// (0118 point 1): a session write above it is `LOOSER_LIMIT`.
    pub fn fwd_loosest(&self) -> u32 {
        self.persistent_fwd.iter().copied().max().unwrap_or(0).min(BUILTIN_FWD_POWER_MW)
    }

    /// `LIMIT_FWD_POWER` as answered and echoed (0118 point 3): the limit in force for the band
    /// of the DUC0 frequency when it lies in a TX range, else the session value in force.
    pub fn fwd_power_answer(&self) -> u32 {
        let v = self.fwd_power_in_force();
        match (self.fwd_band, self.fwd_opened) {
            (Some(_), Some(limit)) => v.min(limit),
            (Some(b), None) => v.min(self.persistent_fwd[b]),
            (None, _) => v,
        }
    }

    /// The persistent forward-power limits per band changed (the stored configuration at start,
    /// or a `SET_CONFIG`; [`crate::record::band_limits_mw`], C-3 lost: 0 W). A session value looser
    /// than the new loosest persistent value returns to it (A3.4 rule 2; 0118 point 1).
    pub fn set_persistent_fwd_power(&mut self, per_band_mw: [u32; record::TX_BANDS.len()]) {
        self.persistent_fwd = core::array::from_fn(|i| per_band_mw[i].min(record::TX_BANDS[i].2 as u32 * 100));
        if self.limit_fwd_power > self.fwd_loosest() {
            self.limit_fwd_power = 0;
        }
    }

    /// The persistent S2 and T3 changed (the stored configuration at start, or a `SET_CONFIG`):
    /// C-3 tags 9 (S2 × 100) and 10 (T3, 0.1 °C) tighten the build's values; a session value
    /// looser than the new persistent one returns to it (A3.4 rule 2). Nothing while the build
    /// holds no S2 and T3.
    pub fn set_persistent_s2_t3(&mut self, c3_s2_x100: Option<u16>, c3_t3_dc: Option<u16>) {
        let Some((s2, t3)) = crate::calset::build_s2_t3() else { return };
        let t3 = t3.max(0) as u32;
        let s2 = c3_s2_x100.map_or(s2, |v| s2.min(v as u32 * 10));
        let t3 = c3_t3_dc.map_or(t3, |v| t3.min(v as u32 * 100));
        (self.persistent_s2, self.persistent_t3) = (Some(s2), Some(t3));
        if self.limit_swr > s2 {
            self.limit_swr = 0;
        }
        if self.limit_pa_temp > t3 {
            self.limit_pa_temp = 0;
        }
    }

    /// S2 in force (1000 × SWR): the session value where set (never above the persistent one),
    /// else the persistent; `None` while the build holds no S2 (the SWR row then has none).
    pub fn s2_in_force(&self) -> Option<u32> {
        self.persistent_s2.map(|p| if self.limit_swr == 0 { p } else { self.limit_swr.min(p) })
    }

    /// T3 in force (m°C), as [`RegMap::s2_in_force`].
    pub fn t3_in_force(&self) -> Option<u32> {
        self.persistent_t3.map(|p| if self.limit_pa_temp == 0 { p } else { self.limit_pa_temp.min(p) })
    }

    /// Current value of a readable address, `None` if the address is not in the map.
    pub fn read(&self, a: u16, tx: &TxCore) -> Option<u32> {
        Some(match a {
            0x0000..=0x00CF => self.record[a as usize],
            CAP_REQUEST => 0,
            STREAM_STATUS => self.stream_status,
            LINK_STATUS => self.link_status,
            WRITE_STATUS => self.write_status,
            TX_ARM_TOKEN => tx.token(),
            TX_ARM => 0,
            TX_ARM_STATE => tx.arm_state_reg(),
            TX_STATE => self.tx_state,
            TX_MODE_CLASS => self.tx_mode_class as u32,
            KEYED_TIMEOUT => self.keyed_timeout_ms,
            WATCHDOG_STATE => self.watchdog_state(),
            SAFETY_STATE => self.faults.safety_state(),
            FAULT_CODE => self.faults.first_code(),
            FAULT_CLASS => self.faults.class(),
            LIMIT_INHIBIT => self.limit_inhibit,
            LIMIT_STATUS => self.limit_status,
            FAULT_FLAGS => self.faults.flags(),
            TRIP_COUNT => self.trip_count,
            FAULT_CLEAR => 0,
            LIMIT_TX_TIME => self.tx_time_in_force(),
            LIMIT_FWD_POWER => self.fwd_power_answer(),
            // S2 and T3 in force once the build holds them (P-PWR-2, 0094 (b); T-A3-03); until
            // then 0 (not known, 0074).
            LIMIT_SWR => self.s2_in_force().unwrap_or(0),
            LIMIT_PA_TEMP => self.t3_in_force().unwrap_or(0),
            // Only the registers of present sensors exist (telemetry::PRESENT; T-B9-06).
            TLM_PA_TEMP0 => self.tlm.pa_temp as u32,
            TLM_PA_CURRENT => self.tlm.pa_current,
            TLM_SWR => self.tlm.swr,
            // A value is valid only once its P-SEN-1 law is set (telemetry.rs).
            SENSOR_VALID => self.tlm.sensor_valid,
            ATU_TUNE => self.atu_tune,
            ATU_STATE => self.atu_state,
            ATU_MODE => self.atu_mode,
            // Unknown (0) until P-ANT-1; then the connector the latch was written with (0099).
            ANT_STATE => self.ant_select,
            ANT_SELECT => self.ant_select,
            // Group 6 only once P-RF-4 is set (0101 point 4).
            RX_PREAMP if self.frontend.present() => self.frontend.preamp(),
            FRONTEND_STATE if self.frontend.present() => self.frontend.state(),
            _ => return None,
        })
    }

    fn reject(&mut self, a: u16, why: WriteReject) {
        self.reject_counter = self.reject_counter.wrapping_add(1);
        self.write_status = ((a as u32) << 16) | ((self.reject_counter as u32) << 8) | why as u32;
    }

    /// Handle one host packet (B8.4: pairs in order; answers carry the value in force).
    pub fn handle<R: Keyer>(&mut self, packet: &[u8], c: &mut WriteCtx<'_, R>) -> Answer {
        let mut ans = Answer { pairs: heapless::Vec::new(), record_sent: false, not_owner: false, arm_changed: false, atu_noop: false };
        // The band whose LIMIT_FWD_POWER in force the answers carry (0118 point 3).
        self.fwd_band = c.path.tx_band();
        self.fwd_opened = self.fwd_band.filter(|&b| crate::mgmt::write::measurement_opens(b, c.path.measurement())).map(|b| c.path.band_limit_mw(b));
        for (a, v) in pairs(packet) {
            let push = |ans: &mut Answer, p: Pair| {
                let _ = ans.pairs.push(p);
            };
            // CAP_REQUEST is accepted from any host (B4.4, B8.5).
            if a == CAP_REQUEST {
                if v == 1 {
                    push(&mut ans, (a, v));
                    for (i, r) in self.record.iter().enumerate() {
                        push(&mut ans, (i as u16, *r));
                    }
                    ans.record_sent = true;
                } else {
                    self.reject(a, WriteReject::BadValue);
                    push(&mut ans, (a, 0));
                    push(&mut ans, (WRITE_STATUS, self.write_status));
                }
                continue;
            }
            let in_force = self.read(a, c.tx);
            // Order (B8.4): "BUSY takes precedence over every other reason; then NOT_OWNER", so
            // an unknown address from a non-owner is NOT_OWNER and falls under its limit (B8.5).
            let why = if c.busy {
                Some(WriteReject::Busy)
            } else if !c.from_owner {
                ans.not_owner = true;
                Some(WriteReject::NotOwner)
            } else if in_force.is_none() {
                Some(WriteReject::UnknownAddress)
            } else {
                self.write(a, v, c, &mut ans)
            };
            let value = self.read(a, c.tx).unwrap_or(0);
            match why {
                None => {
                    // For TX_ARM the answer is TX_ARM_STATE (B8.4).
                    if a == TX_ARM {
                        push(&mut ans, (TX_ARM_STATE, c.tx.arm_state_reg()));
                    } else {
                        push(&mut ans, (a, value));
                    }
                    if a == ATU_TUNE && ans.atu_noop {
                        ans.atu_noop = false;
                        push(&mut ans, (ATU_STATE, self.atu_state));
                    }
                }
                Some(r) => {
                    self.reject(a, r);
                    push(&mut ans, (if a == TX_ARM { TX_ARM_STATE } else { a }, if a == TX_ARM { c.tx.arm_state_reg() } else { value }));
                    push(&mut ans, (WRITE_STATUS, self.write_status));
                }
            }
        }
        ans
    }

    /// An owner's write to a known address. `None` = accepted.
    fn write<R: Keyer>(&mut self, a: u16, v: u32, c: &mut WriteCtx<'_, R>, ans: &mut Answer) -> Option<WriteReject> {
        match a {
            TX_ARM => {
                let before = c.tx.arm_state_reg();
                let mut arm = c.arm;
                // An inhibit of Table A3-2 refuses the arm (B10.2; LIMIT_INHIBIT).
                arm.inhibit |= c.path.limit_inhibit() != 0;
                arm.mode_class_declared = self.tx_mode_class != 0;
                arm.watchdog_ok = self.watchdog_written == Some(true) && self.watchdog_effective();
                let was_armed = c.tx.state() != tx::ArmState::Disarmed;
                let _ = c.tx.write_tx_arm(v, &arm, c.rf);
                self.armed = c.tx.state() != tx::ArmState::Disarmed;
                // The arm confirmation is t_ref of the 10 ms edge rule until a packet of the
                // session has the bit at 1 (B11.6a).
                if self.armed && !was_armed {
                    c.path.arm_confirmed(c.now);
                }
                // A rejected arm precondition is reported in TX_ARM_STATE only (B8.4).
                ans.arm_changed = c.tx.arm_state_reg() != before;
                None
            }
            TX_MODE_CLASS => match tx::check_mode_class(v) {
                Ok(m) => {
                    self.tx_mode_class = m;
                    None
                }
                Err(e) => Some(e),
            },
            KEYED_TIMEOUT => match tx::check_keyed_timeout(v) {
                Ok(t) => {
                    self.keyed_timeout_ms = t;
                    None
                }
                Err(e) => Some(e),
            },
            FAULT_CLEAR => {
                // A3.5 "Clearing" (B8.4; 0039; Table B8-2 0x0215): the latch's rules. The
                // condition of each class 1 code: WDT_RESET_AT_START always gone (the clear
                // acknowledges a past event); SWR_REPEATED gone when unkeyed; PA_OVERTEMP gone below
                // T4 minus the hysteresis (limits.rs; never while P-PWR-2 is pending). The board then clears its own latch.
                let keyed = c.tx.keyed().is_some();
                let gone = |code: u8| match code {
                    g7250_safety::fault::code::WDT_RESET_AT_START => true,
                    g7250_safety::fault::code::SWR_REPEATED => !keyed,
                    // Below T4 minus the hysteresis; never while P-PWR-2 is pending.
                    g7250_safety::fault::code::PA_OVERTEMP => c.path.pa_overtemp_gone(),
                    _ => false,
                };
                let gone_mask = (1..32u8).filter(|&i| gone(i)).fold(0u32, |m, i| m | 1 << i);
                let mut f = self.faults;
                match f.clear(v, c.now, gone) {
                    Ok(()) => {
                        self.faults = f;
                        self.fault_cleared = Some(FaultCleared { value: v, now_ms: c.now, gone_mask });
                        None
                    }
                    Err(g7250_safety::fault::ClearReject::NotClearable) => Some(WriteReject::NotClearable),
                    Err(g7250_safety::fault::ClearReject::BadValue) => Some(WriteReject::BadValue),
                }
            }
            LIMIT_TX_TIME => {
                // Equal to or stricter than the persistent value, not only the built-in one
                // (A3.4 rule 2).
                if v == 0 || v <= self.persistent_tx_time.min(BUILTIN_TX_TIME_MS) {
                    self.limit_tx_time = v;
                    None
                } else {
                    Some(WriteReject::LooserLimit)
                }
            }
            LIMIT_FWD_POWER => {
                // Against the loosest band's persistent value (A3.4 rule 2; 0118 point 1).
                if v == 0 || v <= self.fwd_loosest() {
                    self.limit_fwd_power = v;
                    None
                } else {
                    Some(WriteReject::LooserLimit)
                }
            }
            // Against the persistent S2 and T3 once the build holds them (T-A3-03; 0094 (b)):
            // equal or stricter accepted, looser LOOSER_LIMIT, 0 back to the persistent value;
            // until then NOT_CALIBRATED (A1.12 item 4).
            LIMIT_SWR => match self.persistent_s2 {
                None => Some(WriteReject::NotCalibrated),
                // An SWR below 1.0 is no SWR (spec 7e4b018c, T-B8-18): BAD_VALUE, nothing changed;
                // 0 stays back to the persistent value, 1000 (1.0) is accepted.
                Some(_) if v != 0 && v < 1_000 => Some(WriteReject::BadValue),
                Some(p) if v == 0 || v <= p => {
                    self.limit_swr = v;
                    None
                }
                Some(_) => Some(WriteReject::LooserLimit),
            },
            LIMIT_PA_TEMP => match self.persistent_t3 {
                None => Some(WriteReject::NotCalibrated),
                Some(p) if v == 0 || v <= p => {
                    self.limit_pa_temp = v;
                    None
                }
                Some(_) => Some(WriteReject::LooserLimit),
            },
            ATU_TUNE => {
                let r = c.path.atu_tune(v, c.now, c.tx, &c.key, c.rf);
                self.atu_state = c.path.atu_state(c.tx);
                self.atu_tune = c.path.atu_tune_in_force();
                match r {
                    Ok(AtuWrite::NoOp) => {
                        ans.atu_noop = true;
                        None
                    }
                    Ok(_) => None,
                    Err(e) => Some(e),
                }
            }
            // 0099: READ_ONLY until P-ANT-1 is set (the answer carries 0); then a connector of
            // record `antennas` [7:0]; an RF-path relay of A3.9 (KEYED while keyed; in a CW gap the
            // hang delay ends first, reason 6).
            ANT_SELECT => {
                if self.ant.is_none() {
                    return Some(WriteReject::ReadOnly);
                }
                if v == 0 || v > self.record[0x1C] & 0xFF {
                    return Some(WriteReject::BadValue);
                }
                if let Err(e) = c.path.rf_path_change(c.tx, c.rf) {
                    return Some(e);
                }
                self.ant_select = v;
                None
            }
            // 0100: the key path holds the mode (an RF-path relay; NOT_CALIBRATED until P-ATU-1).
            ATU_MODE => {
                let r = c.path.atu_mode_write(v, c.tx, c.rf);
                self.atu_mode = c.path.atu_mode(c.tx);
                self.atu_state = c.path.atu_state(c.tx);
                r.err()
            }
            // 0101: 0 off, 1 on; an RF-path relay of A3.9 (KEYED while keyed; in a CW gap the
            // hang delay ends first, reason 6).
            RX_PREAMP => {
                if v > 1 {
                    return Some(WriteReject::BadValue);
                }
                if let Err(e) = c.path.rf_path_change(c.tx, c.rf) {
                    return Some(e);
                }
                self.frontend.set_preamp(v == 1);
                None
            }
            _ => Some(WriteReject::ReadOnly),
        }
    }

    /// The pairs pushed to the owner at a session start (B10.2 item 1; B8.2): the arm, stream
    /// and link state and every status register a host reads without writing.
    pub fn session_start_pairs(&self, tx: &TxCore) -> [Pair; 10] {
        [
            (TX_ARM_TOKEN, tx.token()),
            (TX_ARM_STATE, tx.arm_state_reg()),
            (TX_STATE, self.tx_state),
            (WATCHDOG_STATE, self.watchdog_state()),
            (STREAM_STATUS, self.stream_status),
            (LINK_STATUS, self.link_status),
            // The fault state in force: a fault that stands over a session start (class 2 until
            // reset, a class 1 not cleared) reads 1 (A3.5; Table B8-2).
            (SAFETY_STATE, self.faults.safety_state()),
            (SENSOR_VALID, self.tlm.sensor_valid),
            (ATU_STATE, self.atu_state),
            (ANT_STATE, self.ant_select),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use g7250_safety::tx::MEASURED;

    struct Rf;
    impl g7250_safety::tx::RfActuator for Rf {
        fn unkey(&mut self) {}
    }
    impl Keyer for Rf {
        fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
            false
        }
        fn cw_element(&mut self, _on: bool) {}
        fn atu_step(&mut self, _now: u64) -> Option<bool> {
            None
        }
    }

    fn map() -> RegMap {
        RegMap::new(record::build(&record::Params { fw_version: 0x0001_0001, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None }))
    }

    #[test]
    fn an_address_change_while_armed_drops_the_arm_with_session_changed_b3_9_f() {
        // B3.9-f: a Set IP to a new address ends the session (A1.11a): the arm drops with
        // SESSION_CHANGED (Table A3-1), a new token, and the session values return.
        let mut m = map();
        m.tx_mode_class = 1;
        m.armed = true;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut Rf);
        let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let v = tx.token() ^ tx::ARM_MAGIC;
        let _ = tx.write_tx_arm(v, &arm, &mut Rf);
        assert_eq!(tx.state(), tx::ArmState::Armed, "armed first");
        let token = tx.token();
        end_session(&mut m, &mut tx, &mut path, EndDrop::Reason(tx::DropReason::SessionChanged), &mut Rf);
        assert_eq!(tx.state(), tx::ArmState::Disarmed);
        assert_eq!((tx.arm_state_reg() >> 16) & 0xFF, tx::DropReason::SessionChanged as u32, "drop reason SESSION_CHANGED");
        assert_ne!(tx.token(), token, "a new token");
        assert!(!m.armed);
        assert_eq!(m.tx_mode_class, 0, "session values back (Table B8-2)");
        // A takeover while not armed still drops with TAKEOVER and a new token (A2.4 step 1).
        let token = tx.token();
        end_session(&mut m, &mut tx, &mut path, EndDrop::Takeover, &mut Rf);
        assert_eq!((tx.arm_state_reg() >> 16) & 0xFF, tx::DropReason::Takeover as u32);
        assert_ne!(tx.token(), token);
    }

    #[test]
    fn link_status_word_and_the_bit_17_latch_b2_3_i() {
        let mut m = map();
        assert_eq!(m.link_status, 1 << 24, "before the first link read: down, refusal reason 1 (B5.8)");
        m.set_link(true, true, true);
        assert_eq!(m.link_status, 100 | 1 << 16);
        m.set_link(true, false, false);
        assert_eq!(m.link_status, 10 | 1 << 24, "below 100 Mbit/s: refusal bit 24 (B5.8)");
        m.set_link(false, false, false);
        assert_eq!(m.link_status, 1 << 24, "down: speed 0, refusal reason 1 (B5.8)");
        // A non-default port asked for: bit 17, once; kept over a link change.
        assert!(!m.port_not_honoured(false));
        assert!(m.port_not_honoured(true));
        assert!(!m.port_not_honoured(true), "already set: logged once");
        m.set_link(true, true, false);
        assert_eq!(m.link_status, 100 | LINK_PORT_NOT_HONOURED, "latched over a link change");
        // Until the next session.
        m.link_session_start();
        assert_eq!(m.link_status, 100);
        assert!(m.port_not_honoured(true), "the next session's General packet sets it again");
        // The CH394 software reset (net.rs chip_reset_link_down): the link is taken as down,
        // Link { up: false, mbit_100: false, full_duplex: false }, until PHY_CFG shows it up.
        // Speed 0 and refusal reason 1 as for any down link (B5.8), bit 17 kept.
        m.set_link(false, false, false);
        assert_eq!(m.link_status, 1 << 24 | LINK_PORT_NOT_HONOURED, "after the CH394 reset");
        // Up again at 100 Mbit/s: the refusal clears.
        m.set_link(true, true, true);
        assert_eq!(m.link_status, 100 | 1 << 16 | LINK_PORT_NOT_HONOURED);
    }

    #[test]
    fn stream_status_before_any_session_is_9_in_every_byte() {
        // B8-SS-d (Table B8-3): DDC0, DUC0, microphone and wideband each read 9 before a session.
        let m = map();
        assert_eq!(m.stream_status, 0x0909_0909);
        assert_eq!(m.stream_status, crate::stream::register(9, 9, 9, 9));
    }

    fn packet(pairs: &[Pair]) -> std::vec::Vec<u8> {
        let mut v = std::vec![0, 0, 0, 0];
        for (a, d) in pairs {
            v.extend_from_slice(&a.to_be_bytes());
            v.extend_from_slice(&d.to_be_bytes());
        }
        v
    }

    fn run(m: &mut RegMap, tx: &mut TxCore, owner: bool, p: &[Pair]) -> Answer {
        run_at(m, tx, owner, p, 0)
    }

    fn run_at(m: &mut RegMap, tx: &mut TxCore, owner: bool, p: &[Pair], now: u64) -> Answer {
        let mut rf = Rf;
        let mut path = KeyPath::new();
        let mut c = WriteCtx { from_owner: owner, busy: false, tx, rf: &mut rf, arm: ArmContext { run: true, level1_active: true, ..Default::default() }, key: KeyContext::default(), path: &mut path, now };
        m.handle(&packet(p), &mut c)
    }

    #[test]
    fn factory_reads_of_limit_swr_and_limit_pa_temp_are_0_not_known_t_a3_03() {
        // Until the calibration set holds S2 and T3 (P-PWR-2), neither limit has a value, not
        // even a built-in one: GET_CONFIG leaves out tags 9 and 10 (0074). A register answer
        // must carry a value (B8.4), so they read 0, "not known", and writes get NOT_CALIBRATED
        // (A1.12 item 4; T-A1-64). LIMIT_TX_TIME and LIMIT_FWD_POWER have built-in values and
        // read them (Table B8-2).
        let mut m = map();
        // A build without P-PWR-2 (every release; the emulator keying build holds one: below).
        assert_eq!(m.persistent_s2.is_some(), crate::calset::build_s2_t3().is_some());
        (m.persistent_s2, m.persistent_t3) = (None, None);
        let tx = TxCore::new(1, &MEASURED);
        assert!(!MEASURED.complete_for_tx(), "factory state: no calibration set");
        assert_eq!((m.read(LIMIT_SWR, &tx), m.read(LIMIT_PA_TEMP, &tx)), (Some(0), Some(0)));
        assert_eq!((m.read(LIMIT_TX_TIME, &tx), m.read(LIMIT_FWD_POWER, &tx)), (Some(BUILTIN_TX_TIME_MS), Some(BUILTIN_FWD_POWER_MW)));
        // A write, stricter or 0: NOT_CALIBRATED, and the answer still carries 0.
        let mut tx = tx;
        let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, 1500), (LIMIT_PA_TEMP, 60_000), (LIMIT_SWR, 0)]);
        for i in [0, 2, 4] {
            assert_eq!(a.pairs[i].1, 0, "answer {i}: {:?}", a.pairs[i]);
            assert_eq!(a.pairs[i + 1].1 & 0xFF, WriteReject::NotCalibrated as u32);
        }
        // Read again after a session end: still 0.
        m.session_end();
        assert_eq!((m.read(LIMIT_SWR, &tx), m.read(LIMIT_PA_TEMP, &tx)), (Some(0), Some(0)));
    }

    #[test]
    fn once_the_build_holds_s2_and_t3_limit_swr_and_limit_pa_temp_work_as_the_other_limits_t_a3_03() {
        // T-A3-03 (0094 (b)): against the persistent S2 (3.0) and T3 (70 degC).
        let mut m = map();
        (m.persistent_s2, m.persistent_t3) = (Some(3_000), Some(70_000));
        let mut tx = TxCore::new(1, &MEASURED);
        assert_eq!((m.read(LIMIT_SWR, &tx), m.read(LIMIT_PA_TEMP, &tx)), (Some(3_000), Some(70_000)), "the persistent values");
        // Stricter accepted, carried in the answer and in force; equal accepted; looser refused.
        let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, 2_000), (LIMIT_PA_TEMP, 60_000)]);
        assert_eq!((a.pairs[0].1, a.pairs[1].1), (2_000, 60_000));
        assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(2_000), Some(60_000)));
        let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, 3_000), (LIMIT_PA_TEMP, 70_000)]);
        assert_eq!((a.pairs[0].1, a.pairs[1].1), (3_000, 70_000), "equal to the persistent: accepted (regmap.rs:669, sweep a7fec969)");
        // Below SWR 1.0 (spec 7e4b018c, T-B8-18): BAD_VALUE, the value in force unchanged; 1.0 itself
        // accepted.
        run(&mut m, &mut tx, true, &[(LIMIT_SWR, 2_000)]);
        for bad in [1u32, 500, 999] {
            let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, bad)]);
            assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::BadValue as u32, "{bad}");
            assert_eq!(m.s2_in_force(), Some(2_000), "{bad}: nothing changed");
        }
        let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, 1_000)]);
        assert_eq!(a.pairs[0].1, 1_000, "SWR 1.0 accepted");
        run(&mut m, &mut tx, true, &[(LIMIT_SWR, 0)]);
        let a = run(&mut m, &mut tx, true, &[(LIMIT_SWR, 3_001), (LIMIT_PA_TEMP, 70_001)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::LooserLimit as u32);
        assert_eq!(a.pairs[3].1 & 0xFF, WriteReject::LooserLimit as u32);
        // 0: back to the persistent value; so does a session end.
        run(&mut m, &mut tx, true, &[(LIMIT_PA_TEMP, 50_000), (LIMIT_SWR, 0)]);
        assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(3_000), Some(50_000)));
        m.session_end();
        assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(3_000), Some(70_000)));
        // This build: the emulator keying build's P-PWR-2 (S2 3.0, T3 70 degC), tightened by C-3
        // tags 9 (S2 x 100) and 10 (T3, 0.1 degC); a session value looser than the new one drops.
        if let Some((s2, t3)) = crate::calset::build_s2_t3() {
            let mut m = map();
            assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(s2), Some(t3 as u32)));
            m.limit_swr = 2_800;
            m.set_persistent_s2_t3(Some(250), Some(650));
            assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(2_500), Some(65_000)));
            assert_eq!(m.limit_swr, 0, "looser than the new persistent S2: back to it");
            m.set_persistent_s2_t3(None, None);
            assert_eq!((m.s2_in_force(), m.t3_in_force()), (Some(s2), Some(t3 as u32)));
        }
    }

    #[test]
    fn fault_clear_of_a_class_1_code_after_10_s_t_a3_23() {
        use g7250_safety::fault::code::WDT_RESET_AT_START;
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        m.faults.raise_counted(WDT_RESET_AT_START, 1_000, 1);
        assert_eq!((m.read(FAULT_CODE, &tx), m.read(FAULT_CLASS, &tx)), (Some(17), Some(1)));
        // Under 10 s after the entry: NOT_CLEARABLE, nothing cleared, nothing for the board.
        let a = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, 17)], 10_999);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::NotClearable as u32);
        assert_eq!((m.read(FAULT_FLAGS, &tx), m.fault_cleared), (Some(1 << 17), None));
        // Another value: BAD_VALUE.
        let a = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, 2)], 20_000);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::BadValue as u32);
        // After 10 s: cleared, and the board is told.
        let _ = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, 17)], 11_000);
        assert_eq!((m.read(SAFETY_STATE, &tx), m.read(FAULT_FLAGS, &tx)), (Some(0), Some(0)));
        let fc = m.fault_cleared.expect("the board is told");
        assert_eq!((fc.value, fc.now_ms), (17, 11_000));
        // The board clears its latch by this judgement, not a rule of its own (PA_OVERTEMP
        // included, once P-PWR-2 gives T4; PLAN 23 G6).
        assert!(fc.gone(WDT_RESET_AT_START));
        assert!(!fc.gone(g7250_safety::fault::code::PA_OVERTEMP), "not gone while P-PWR-2 is pending");
        assert!(fc.gone(g7250_safety::fault::code::SWR_REPEATED), "unkeyed");
        let mut latch = g7250_safety::fault::Faults::new();
        latch.raise_counted(WDT_RESET_AT_START, 1_000, 1);
        assert_eq!(latch.clear(fc.value, fc.now_ms, |c| fc.gone(c)), Ok(()), "the latch clears as the map did");
    }

    #[test]
    fn a_fault_clear_leaves_the_arm_the_fault_dropped_disarmed_until_the_host_arms_again_t_a3_04() {
        // T-A3-04 (A3.5 "Clearing": a clear does not re-arm; A3.2): armed, an SWR_REPEATED entry
        // drops the arm with FAULT (6) as the board's fault entry does it (p2.rs sync_faults:
        // tx.drop(Fault), regs.armed false). FAULT_CLEAR with the current code, the condition gone
        // (unkeyed) and 10 s after the entry is accepted and clears the latch; TX_ARM_STATE still
        // reads disarmed with drop reason 6, the token is the one the drop issued, and nothing in
        // the answer is an armed state. Positive control: a TX_ARM with that token then arms.
        use g7250_safety::fault::code::SWR_REPEATED;
        let mut m = map();
        m.tx_mode_class = 1;
        m.watchdog_written = Some(true);
        let mut tx = TxCore::new(1, &measured_with_atu());
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = run(&mut m, &mut tx, true, &[(TX_ARM, v)]);
        assert_eq!((a.pairs[0].0, a.pairs[0].1 & 0xF), (TX_ARM_STATE, 1), "armed first: {:?}", a.pairs);
        // The fault entry.
        m.faults.raise_counted(SWR_REPEATED, 1_000, 1);
        assert!(tx.drop(tx::DropReason::Fault, &mut Rf), "armed: the drop is pushed");
        m.armed = false;
        let (token, dropped) = (tx.token(), tx.arm_state_reg());
        assert_eq!((dropped & 0xF, dropped >> 16 & 0xFF), (0, tx::DropReason::Fault as u32));
        // The clear: accepted, the latch empty.
        let a = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, SWR_REPEATED as u32)], 11_000);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "accepted: {:?}", a.pairs);
        assert_eq!((m.read(SAFETY_STATE, &tx), m.read(FAULT_FLAGS, &tx)), (Some(0), Some(0)), "cleared");
        assert!(m.fault_cleared.is_some(), "the board is told to clear its latch");
        // Not re-armed: the state, the reason, the token as the drop left them.
        assert!(!a.pairs.iter().any(|p| p.0 == TX_ARM_STATE && p.1 & 0xF != 0), "no armed state in the answer: {:?}", a.pairs);
        assert_eq!((tx.state(), tx.arm_state_reg(), tx.token(), m.armed), (tx::ArmState::Disarmed, dropped, token, false), "a clear does not re-arm");
        assert_eq!(m.read(TX_ARM_STATE, &tx), Some(dropped));
        // Positive control: the host arms again with the token the drop issued.
        let a = run_at(&mut m, &mut tx, true, &[(TX_ARM, token ^ tx::ARM_MAGIC)], 12_000);
        assert_eq!((a.pairs[0].0, a.pairs[0].1 & 0xF), (TX_ARM_STATE, 1), "armed by the host: {:?}", a.pairs);
    }

    #[test]
    fn after_a_watchdog_reset_tx_arm_state_reads_reset_not_fault_with_wdt_reset_at_start_entered_t_a3_38() {
        // T-A3-38 (A1.9; Table A3-1 event 5; A3.5 "Entry"): the start after a processor watchdog
        // reset. A new core (TxCore::new, as every start makes) reads disarmed with drop reason 5
        // RESET; WDT_RESET_AT_START is entered (class 1), and the board's fault entry (p2.rs
        // sync_faults: tx.drop(Fault)) finds the core disarmed: nothing pushed, the token kept,
        // the drop reason still 5, not 6, while SAFETY_STATE reads 1 and FAULT_CODE 17. The
        // FAULT_CLEAR changes it neither. Until the next drop (positive control): armed again, a
        // fault entry then reads 6.
        use g7250_safety::fault::code::{SWR_REPEATED, WDT_RESET_AT_START};
        let mut m = map();
        m.tx_mode_class = 1;
        m.watchdog_written = Some(true);
        let mut tx = TxCore::new(2, &measured_with_atu());
        let token = tx.token();
        m.faults.raise_counted(WDT_RESET_AT_START, 0, 1);
        assert!(!tx.drop(tx::DropReason::Fault, &mut Rf), "disarmed: nothing to push");
        let r = m.read(TX_ARM_STATE, &tx).unwrap();
        assert_eq!((r & 0xF, r >> 16 & 0xFF), (0, tx::DropReason::Reset as u32), "RESET (5), not FAULT (6)");
        assert_eq!(tx.token(), token, "no new token");
        assert_eq!((m.read(SAFETY_STATE, &tx), m.read(FAULT_CODE, &tx), m.read(FAULT_CLASS, &tx)), (Some(1), Some(WDT_RESET_AT_START as u32), Some(1)));
        // The clear, 10 s after the entry: the latch empty, the drop reason still 5.
        let a = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, WDT_RESET_AT_START as u32)], 10_000);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "accepted: {:?}", a.pairs);
        assert_eq!(m.read(SAFETY_STATE, &tx), Some(0));
        assert_eq!(m.read(TX_ARM_STATE, &tx).map(|r| r >> 16 & 0xFF), Some(tx::DropReason::Reset as u32));
        // The next drop: armed, then a fault entry reads FAULT (6).
        let a = run_at(&mut m, &mut tx, true, &[(TX_ARM, token ^ tx::ARM_MAGIC)], 10_001);
        assert_eq!(a.pairs[0].1 & 0xF, 1, "armed: {:?}", a.pairs);
        m.faults.raise_counted(SWR_REPEATED, 10_002, 1);
        assert!(tx.drop(tx::DropReason::Fault, &mut Rf));
        assert_eq!(m.read(TX_ARM_STATE, &tx).map(|r| r >> 16 & 0xFF), Some(tx::DropReason::Fault as u32), "until the next drop");
    }

    #[test]
    fn after_internal_error_every_arm_is_refused_in_fault_and_fault_clear_cannot_lift_it_t_a3_80() {
        // T-A3-80 (g) (A3.9a item 1c; A3.5): an RF off that fails enters INTERNAL_ERROR (19, class
        // 2; main.rs BoardRf::unkey: fault::raise_internal(RF_OFF)). The arm context reads the
        // latch as p2.rs arm_ctx does (in_fault: regs.faults.active()), so every TX_ARM is refused:
        // TX_ARM_STATE disarmed with reject reason IN_FAULT (4); FAULT_CLEAR 19 is NOT_CLEARABLE
        // (class 2), so the refusal holds at every later time. Positive control: the same arm with
        // no fault arms.
        use g7250_safety::fault::code::INTERNAL_ERROR;
        let arm_then_clear = |faulted: bool| {
            let mut m = map();
            m.tx_mode_class = 1;
            m.watchdog_written = Some(true);
            if faulted {
                m.faults.raise_at(INTERNAL_ERROR, 0);
            }
            let mut tx = TxCore::new(1, &measured_with_atu());
            let (mut rf, mut path) = (Rf, KeyPath::new());
            let mut send = |m: &mut RegMap, tx: &mut TxCore, p: &[Pair], now: u64| {
                let arm = ArmContext { run: true, level1_active: true, in_fault: m.faults.active(), ..Default::default() };
                let mut c = WriteCtx { from_owner: true, busy: false, tx, rf: &mut rf, arm, key: KeyContext::default(), path: &mut path, now };
                m.handle(&packet(p), &mut c)
            };
            let mut seen = std::vec::Vec::new();
            for now in [0, 1_000, 60_000, 600_000] {
                let v = tx.token() ^ tx::ARM_MAGIC;
                let a = send(&mut m, &mut tx, &[(TX_ARM, v)], now);
                assert_eq!(a.pairs[0].0, TX_ARM_STATE);
                seen.push((a.pairs[0].1 & 0xF, a.pairs[0].1 >> 8 & 0xFF, tx.state()));
                if tx.state() != tx::ArmState::Disarmed {
                    break;
                }
                let a = send(&mut m, &mut tx, &[(FAULT_CLEAR, INTERNAL_ERROR as u32)], now);
                assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::NotClearable as u32), "at {now}");
                assert_eq!((m.read(FAULT_CODE, &tx), m.read(FAULT_CLASS, &tx)), (Some(INTERNAL_ERROR as u32), Some(2)), "at {now}");
            }
            seen
        };
        let refused = (0, g7250_safety::tx::ArmReject::InFault as u32, tx::ArmState::Disarmed);
        assert_eq!(arm_then_clear(true), [refused; 4], "refused throughout");
        assert_eq!(arm_then_clear(false), [(1, 0, tx::ArmState::Armed)], "with no fault the same arm arms");
    }

    #[test]
    fn cap_request_from_anyone_gives_echo_and_whole_record_in_one_packet() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let a = run(&mut m, &mut tx, false, &[(CAP_REQUEST, 1)]);
        assert!(a.record_sent && !a.not_owner);
        assert_eq!(a.pairs.len(), 1 + record::LEN);
        assert_eq!(a.pairs[0], (CAP_REQUEST, 1));
        assert_eq!(a.pairs[1], (0, 0x4737_3235));
        let mut out = [0u8; MAX_LEN];
        // The echo and the 208 registers of record 1.2 (0142): 1258 bytes.
        assert_eq!(encode(0, &a.pairs, &mut out), 4 + 6 * (1 + record::LEN));
        assert_eq!(record::LEN, 208);
        // Another value: BAD_VALUE, no record.
        let a = run(&mut m, &mut tx, false, &[(CAP_REQUEST, 2)]);
        assert!(!a.record_sent);
        assert_eq!(a.pairs[1].0, WRITE_STATUS);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::BadValue as u32);
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn non_owner_unknown_read_only_padding() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let a = run(&mut m, &mut tx, false, &[(TX_MODE_CLASS, 1)]);
        assert!(a.not_owner);
        assert_eq!(a.pairs[0], (TX_MODE_CLASS, 0));
        assert_eq!(a.pairs[1].1, ((TX_MODE_CLASS as u32) << 16) | (1 << 8) | 3);
        assert_eq!(m.tx_mode_class, 0);
        // Read-only, the record included, answered with the current value.
        let a = run(&mut m, &mut tx, true, &[(0x0002, 5), (ATU_STATE, 1)]);
        assert_eq!(a.pairs[0], (0x0002, 0xD0));
        assert_eq!(a.pairs[1].1 & 0xFF, 2);
        assert_eq!(a.pairs[2], (ATU_STATE, 5));
        // Unknown and absent-group addresses: value 0 and UNKNOWN_ADDRESS.
        let a = run(&mut m, &mut tx, true, &[(0x0600, 1), (0x00D0, 1)]);
        assert_eq!(a.pairs[0], (0x0600, 0));
        assert_eq!(a.pairs[1].1 & 0xFF, 1);
        // Padding pairs are not answered; a trailing incomplete pair is ignored.
        let mut p = packet(&[(0xFFFF, 1), (0, 0), (KEYED_TIMEOUT, 300)]);
        p.extend_from_slice(&[0x02, 0x05, 0]);
        let mut rf = Rf;
        let mut path = KeyPath::new();
        let mut c = WriteCtx { from_owner: true, busy: false, tx: &mut tx, rf: &mut rf, arm: ArmContext::default(), key: KeyContext::default(), path: &mut path, now: 0 };
        let a = m.handle(&p, &mut c);
        assert_eq!(a.pairs.as_slice(), &[(KEYED_TIMEOUT, 300)]);
    }

    #[test]
    fn owner_writes_tx_registers() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let a = run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, 3), (KEYED_TIMEOUT, 99), (LIMIT_TX_TIME, 400_000), (LIMIT_TX_TIME, 60_000)]);
        assert_eq!(a.pairs[0], (TX_MODE_CLASS, 3));
        assert_eq!(a.pairs[1], (KEYED_TIMEOUT, 500));
        assert_eq!(a.pairs[2].1 & 0xFF, WriteReject::BadValue as u32);
        assert_eq!(a.pairs[3], (LIMIT_TX_TIME, 300_000));
        assert_eq!(a.pairs[4].1 & 0xFF, WriteReject::LooserLimit as u32);
        assert_eq!(a.pairs[5], (LIMIT_TX_TIME, 60_000));
        // ATU tune and S2/T3: NOT_CALIBRATED (a build without S2 and T3; with them, LIMIT_SWR
        // works as the other limits: the next tests).
        (m.persistent_s2, m.persistent_t3) = (None, None);
        let a = run(&mut m, &mut tx, true, &[(ATU_TUNE, 1), (LIMIT_SWR, 2000)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::NotCalibrated as u32);
        assert_eq!(a.pairs[3].1 & 0xFF, WriteReject::NotCalibrated as u32);
        // FAULT_CLEAR without a fault.
        let a = run(&mut m, &mut tx, true, &[(FAULT_CLEAR, 0), (FAULT_CLEAR, 7)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::NotClearable as u32);
        assert_eq!(a.pairs[3].1 & 0xFF, WriteReject::BadValue as u32);
        // A class 2 fault (A3.5): the registers report it, and FAULT_CLEAR is NOT_CLEARABLE.
        m.faults.raise(g7250_safety::fault::code::INTERNAL_ERROR);
        assert_eq!((m.read(SAFETY_STATE, &tx), m.read(FAULT_CODE, &tx), m.read(FAULT_FLAGS, &tx), m.read(FAULT_CLASS, &tx)), (Some(1), Some(19), Some(1 << 19), Some(2)));
        let a = run(&mut m, &mut tx, true, &[(FAULT_CLEAR, 19)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::NotClearable as u32);
        assert_eq!(m.read(FAULT_FLAGS, &tx), Some(1 << 19));
        m.faults = g7250_safety::fault::Faults::new();
        // Session end resets the session values.
        m.session_end();
        assert_eq!((m.tx_mode_class, m.read(LIMIT_TX_TIME, &tx)), (0, Some(300_000)));
        // T-A3-06: after the end, with no session, a write (B8.4a: a read) gets the values of
        // A3.6a with NOT_OWNER, all pairs in one answer.
        let a = run(&mut m, &mut tx, false, &[(TX_MODE_CLASS, 3), (KEYED_TIMEOUT, 300), (TX_STATE, 1)]);
        assert!(a.not_owner);
        assert_eq!(a.pairs[0], (TX_MODE_CLASS, 0));
        assert_eq!(a.pairs[2], (KEYED_TIMEOUT, 500));
        assert_eq!(a.pairs[4], (TX_STATE, 0));
        assert_eq!(a.pairs.len(), 6);
    }

    #[test]
    fn tx_mode_class_changes_only_on_an_accepted_other_value_t_a3_77() {
        // T-A3-77 (coverage audit; A3.9c): the board unkeys when TX_MODE_CLASS reads otherwise
        // after a request (p2.rs). So a write of the value in force, and a refused write, must
        // leave it as it was; only an accepted other value changes it.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        m.watchdog_written = Some(true);
        run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, 2)]);
        assert_eq!(m.tx_mode_class, 2);
        for v in [2, 0, 5, u32::MAX] {
            run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, v)]);
            assert_eq!(m.tx_mode_class, 2, "a write of {v}: the value in force, or refused");
        }
        let a = run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, 0)]);
        assert_eq!((a.pairs[0], a.pairs[1].1 & 0xFF), ((TX_MODE_CLASS, 2), WriteReject::BadValue as u32), "0 refused, the class in force answered");
        run(&mut m, &mut tx, false, &[(TX_MODE_CLASS, 3)]);
        assert_eq!(m.tx_mode_class, 2, "not the owner: no change");
        run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, 3)]);
        assert_eq!(m.tx_mode_class, 3, "another value from the owner: changed");
    }

    #[test]
    fn tx_arm_is_answered_with_tx_arm_state_and_refused() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = run(&mut m, &mut tx, true, &[(TX_ARM, v)]);
        assert_eq!(a.pairs[0].0, TX_ARM_STATE);
        // This build (r1.0, uncalibrated): NOT_CALIBRATED, reason 12 in [15:8], disarmed (T-B10-03).
        assert_eq!(a.pairs[0].1 & 0xF, 0);
        assert_eq!((a.pairs[0].1 >> 8) & 0xFF, 12);
        assert!(a.arm_changed);
    }

    #[test]
    fn t_b8_21_answers_to_non_owners_have_their_own_counter() {
        let mut q = Port7250Seq::default();
        // A's stream and C's answers interleaved: neither shows a gap.
        assert_eq!((q.next_owner(), q.next_other(), q.next_owner(), q.next_other(), q.next_other(), q.next_owner()), (0, 0, 1, 1, 2, 2));
        // A's session ends or B takes over: the session's counter restarts, C's does not.
        q.session_reset();
        assert_eq!((q.next_owner(), q.next_other()), (0, 3));
        // Only a reset of the radio (a new value) starts it again.
        assert_eq!(Port7250Seq::default().next_other(), 0);
    }

    #[test]
    fn watchdog_state_bits() {
        let mut m = map();
        assert_eq!(m.watchdog_state(), 0b110);
        assert!(m.watchdog_effective());
        m.watchdog_written = Some(false);
        assert_eq!(m.watchdog_state(), 0b000);
        assert!(!m.watchdog_effective());
        m.armed = true;
        assert_eq!(m.watchdog_state(), 0b010);
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn ant_select_read_only_until_p_ant_1_then_a_connector_kept_for_the_same_host_0099() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        // Before P-ANT-1: READ_ONLY, the answer 0; ANT_STATE 0; record antennas bit 8 = 0.
        let a = run(&mut m, &mut tx, true, &[(ANT_SELECT, 2)]);
        assert_eq!(a.pairs[0], (ANT_SELECT, 0));
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::ReadOnly as u32);
        assert_eq!(m.record[0x1C] >> 8 & 1, 0);
        // A simulated P-ANT-1 (default 1): 2 gives ANT_STATE 2; 0 and 3 are BAD_VALUE (two
        // connectors).
        m.ant = Some(AntParams { default: 1 });
        m.ant_select = 1;
        let a = run(&mut m, &mut tx, true, &[(ANT_SELECT, 2)]);
        assert_eq!(a.pairs.as_slice(), &[(ANT_SELECT, 2)]);
        assert_eq!(m.read(ANT_STATE, &tx), Some(2));
        for bad in [0, 3] {
            let a = run(&mut m, &mut tx, true, &[(ANT_SELECT, bad)]);
            assert_eq!((a.pairs[0], a.pairs[1].1 & 0xFF), ((ANT_SELECT, 2), WriteReject::BadValue as u32));
        }
        // Not the owner: NOT_OWNER.
        let a = run(&mut m, &mut tx, false, &[(ANT_SELECT, 1)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::NotOwner as u32);
        // Kept over a stop and a restart by the same host, and at a takeover; the default when
        // another host starts the next session.
        m.session_end();
        m.session_start(true, false);
        assert_eq!(m.ant_select, 2);
        m.session_start(false, true);
        assert_eq!(m.ant_select, 2);
        m.session_start(false, false);
        assert_eq!(m.ant_select, 1);
    }

    #[test]
    fn atu_mode_is_not_calibrated_before_p_atu_1_0100() {
        // The answer carries 0 and ATU_STATE stays 5; a bad value is BAD_VALUE first.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let a = run(&mut m, &mut tx, true, &[(ATU_MODE, 1)]);
        assert_eq!((a.pairs[0], a.pairs[1].1 & 0xFF), ((ATU_MODE, 0), WriteReject::NotCalibrated as u32));
        let a = run(&mut m, &mut tx, true, &[(ATU_MODE, 2)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::BadValue as u32);
        assert_eq!(m.read(ATU_STATE, &tx), Some(ATU_STATE_UNKNOWN));
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn group_6_is_absent_before_p_rf_4_and_rx_preamp_takes_0_or_1_0101() {
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        // Before P-RF-4: unknown addresses; regmap_groups bit 6 = 0.
        let a = run(&mut m, &mut tx, true, &[(RX_PREAMP, 1)]);
        assert_eq!(a.pairs[1].1 & 0xFF, WriteReject::UnknownAddress as u32);
        assert_eq!(m.record[0x53] >> 6 & 1, 0);
        // A simulated P-RF-4.
        m.frontend = crate::frontend::FrontEnd::new(Some(crate::frontend::RfSteps { steps_db: &[0, 10, 20] }));
        let a = run(&mut m, &mut tx, true, &[(RX_PREAMP, 1), (FRONTEND_STATE, 0)]);
        assert_eq!(a.pairs[0], (RX_PREAMP, 1));
        assert_eq!(a.pairs[1], (FRONTEND_STATE, crate::frontend::PREAMP_ON));
        assert_eq!(a.pairs[2].1 & 0xFF, WriteReject::ReadOnly as u32);
        let a = run(&mut m, &mut tx, true, &[(RX_PREAMP, 2)]);
        assert_eq!((a.pairs[0], a.pairs[1].1 & 0xFF), ((RX_PREAMP, 1), WriteReject::BadValue as u32));
    }

    #[test]
    fn limit_tx_time_and_limit_fwd_power_take_exactly_the_built_in_value_item_22() {
        // B8.4, Table B8-2: up to the built-in value taken, one above LOOSER_LIMIT.
        for (a, max) in [(LIMIT_TX_TIME, BUILTIN_TX_TIME_MS), (LIMIT_FWD_POWER, BUILTIN_FWD_POWER_MW)] {
            let mut m = map();
            let mut tx = TxCore::new(1, &MEASURED);
            m.watchdog_written = Some(true);
            let ans = run(&mut m, &mut tx, true, &[(a, max)]);
            assert!(!ans.pairs.iter().any(|p| p.0 == WRITE_STATUS), "{a:#06x} = {max}: taken, {:?}", ans.pairs);
            assert_eq!(if a == LIMIT_TX_TIME { m.limit_tx_time } else { m.limit_fwd_power }, max);
            let ans = run(&mut m, &mut tx, true, &[(a, max + 1)]);
            let ws = ans.pairs.iter().find(|p| p.0 == WRITE_STATUS).expect("refused");
            assert_eq!(ws.1 & 0xFF, WriteReject::LooserLimit as u32, "{a:#06x} = {}", max + 1);
            assert_eq!(if a == LIMIT_TX_TIME { m.limit_tx_time } else { m.limit_fwd_power }, max, "the value in force stays");
        }
    }

    #[test]
    fn limit_tx_time_is_checked_against_the_persistent_c3_value_and_the_strictest_tier_acts_a3_4() {
        // A3.4 rules 1 and 2 (PLAN 22): C-3 tag 7 tightened to 60 s is the persistent tier. A
        // session write must be equal to or stricter than it, the strictest of the three acts,
        // and a session value looser than a new persistent value is replaced by it.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        m.watchdog_written = Some(true);
        assert_eq!(m.tx_time_in_force(), BUILTIN_TX_TIME_MS, "no C-3 applied: the built-in value");
        m.set_persistent_tx_time(60_000);
        assert_eq!(m.tx_time_in_force(), 60_000, "the persistent value acts with no session value");
        assert_eq!(m.read(LIMIT_TX_TIME, &tx), Some(60_000));
        // Looser than the persistent value, though within the built-in one: LOOSER_LIMIT.
        let ans = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 60_001)]);
        assert_eq!(ans.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::LooserLimit as u32));
        assert_eq!(m.tx_time_in_force(), 60_000);
        // Equal and stricter: taken.
        let ans = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 60_000), (LIMIT_TX_TIME, 30_000)]);
        assert!(!ans.pairs.iter().any(|p| p.0 == WRITE_STATUS), "{:?}", ans.pairs);
        assert_eq!(m.tx_time_in_force(), 30_000);
        // The persistent value tightened below the session value: the session value is replaced.
        m.set_persistent_tx_time(20_000);
        assert_eq!((m.limit_tx_time, m.tx_time_in_force()), (0, 20_000));
        // Loosened back (a C-3 correction): a session value stricter than it stays.
        let _ = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 10_000)]);
        m.set_persistent_tx_time(120_000);
        assert_eq!(m.tx_time_in_force(), 10_000);
        // 0 returns the session value to the persistent value; never above the built-in one.
        let _ = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 0)]);
        assert_eq!(m.tx_time_in_force(), 120_000);
        m.set_persistent_tx_time(400_000);
        assert_eq!(m.tx_time_in_force(), BUILTIN_TX_TIME_MS);
        // Session end: back to the persistent value, which stays.
        let _ = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 5_000)]);
        m.set_persistent_tx_time(90_000);
        m.session_end();
        assert_eq!(m.tx_time_in_force(), 90_000);
        // A new persistent value equal to the session value: not looser, so it stays, and acts
        // again when the persistent value is loosened (boundary mutation, m4-plan H1).
        let _ = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 40_000)]);
        m.set_persistent_tx_time(40_000);
        assert_eq!(m.limit_tx_time, 40_000, "equal: kept");
        m.set_persistent_tx_time(90_000);
        assert_eq!(m.tx_time_in_force(), 40_000);
        // The same for LIMIT_FWD_POWER against the loosest band (0118 point 1).
        let _ = run(&mut m, &mut tx, true, &[(LIMIT_FWD_POWER, 30_000)]);
        m.set_persistent_fwd_power([30_000; record::TX_BANDS.len()]);
        assert_eq!(m.limit_fwd_power, 30_000, "equal to the loosest band: kept");
        m.set_persistent_fwd_power([100_000; record::TX_BANDS.len()]);
        assert_eq!(m.fwd_power_in_force(), 30_000);
    }

    #[test]
    fn a_fault_clear_judges_only_codes_0_to_31() {
        // FaultCleared::gone at the mask's width (boundary mutation, m4-plan H1): code 31 is the
        // mask's last bit, 32 is outside it (no bit, no shift past the width). Bit 0 set too, so a
        // '<= 32' mutant dies in a release build as well, where 1 << 32 wraps to bit 0.
        let f = FaultCleared { value: 0, now_ms: 0, gone_mask: 1 | 1 << 31 };
        assert!(f.gone(31));
        assert!(!f.gone(32) && !f.gone(255));
    }

    #[test]
    fn busy_comes_before_not_owner_and_both_before_the_address_check_b8_4_t_b8_10_t_a1_23() {
        // B8.4: "BUSY takes precedence over every other reason; then NOT_OWNER" (0022 §10). An
        // unknown address from a non-owner is NOT_OWNER, so it falls under the NOT_OWNER limit
        // (B8.5); during an update every write is BUSY, the owner's and a non-owner's.
        let reason = |m: &mut RegMap, tx: &mut TxCore, owner: bool, busy: bool, a: u16, v: u32| {
            let p = packet(&[(a, v)]);
            let mut rf = Rf;
            let mut path = KeyPath::new();
            let mut c = WriteCtx { from_owner: owner, busy, tx, rf: &mut rf, arm: ArmContext::default(), key: KeyContext::default(), path: &mut path, now: 0 };
            let ans = m.handle(&p, &mut c);
            (ans.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), ans.not_owner, ans.pairs.first().copied())
        };
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let unknown = 0x00D0;
        assert_eq!(reason(&mut m, &mut tx, false, false, unknown, 1), (Some(WriteReject::NotOwner as u32), true, Some((unknown, 0))));
        assert_eq!(reason(&mut m, &mut tx, true, false, unknown, 1), (Some(WriteReject::UnknownAddress as u32), false, Some((unknown, 0))));
        assert_eq!(reason(&mut m, &mut tx, false, true, unknown, 1).0, Some(WriteReject::Busy as u32), "BUSY before NOT_OWNER");
        assert_eq!(reason(&mut m, &mut tx, true, true, unknown, 1).0, Some(WriteReject::Busy as u32), "BUSY before UNKNOWN_ADDRESS");
        // BUSY on a writable register leaves its value (and before any value check).
        assert_eq!(reason(&mut m, &mut tx, true, true, KEYED_TIMEOUT, 300), (Some(WriteReject::Busy as u32), false, Some((KEYED_TIMEOUT, 500))));
        assert_eq!(reason(&mut m, &mut tx, true, true, KEYED_TIMEOUT, 7).0, Some(WriteReject::Busy as u32), "before BAD_VALUE");
        assert_eq!(m.keyed_timeout_ms, 500);
        // A read-only register from a non-owner: NOT_OWNER, not READ_ONLY.
        assert_eq!(reason(&mut m, &mut tx, false, false, TX_STATE, 1).0, Some(WriteReject::NotOwner as u32));
        // A TX_ARM rejected as BUSY or NOT_OWNER leaves TX_ARM_STATE (0022 §13).
        let before = tx.arm_state_reg();
        let _ = reason(&mut m, &mut tx, false, true, TX_ARM, 1);
        let _ = reason(&mut m, &mut tx, false, false, TX_ARM, 1);
        assert_eq!(tx.arm_state_reg(), before);
    }

    #[test]
    fn the_session_start_pushes_the_safety_state_in_force_not_a_constant_0() {
        // A3.5, Table B8-2 SAFETY_STATE (PLAN 22): a fault that stands when a session starts is
        // in the session-start pushes, as in every read of the register.
        let mut m = map();
        let tx = TxCore::new(1, &MEASURED);
        assert!(m.session_start_pairs(&tx).contains(&(SAFETY_STATE, 0)), "no fault: 0");
        m.faults.raise(g7250_safety::fault::code::INTERNAL_ERROR);
        let pairs = m.session_start_pairs(&tx);
        assert!(pairs.contains(&(SAFETY_STATE, 1)), "{pairs:?}");
        assert_eq!(m.read(SAFETY_STATE, &tx), Some(1), "the same value a read gives");
    }

    #[test]
    fn a_session_end_while_not_armed_pushes_its_new_token_at_the_next_session_start_t_a3_47() {
        // T-A3-47 (A3.2, A3.6): a session that ends while not armed issues a new token, which is
        // pushed at the next session start; TX_ARM_STATE is pushed unchanged.
        let m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let (t0, reg) = (tx.token(), tx.arm_state_reg());
        assert!(m.session_start_pairs(&tx).contains(&(TX_ARM_TOKEN, t0)));
        tx.session_end(&mut Rf);
        assert_ne!(tx.token(), t0, "a new token");
        let pairs = m.session_start_pairs(&tx);
        assert!(pairs.contains(&(TX_ARM_TOKEN, tx.token())), "the new token pushed: {pairs:?}");
        assert!(pairs.contains(&(TX_ARM_STATE, reg)), "TX_ARM_STATE unchanged: {pairs:?}");
    }

    #[test]
    fn a_persistent_limit_of_10_w_with_no_session_value_holds_a_mean_only_detector_to_the_bounds_of_l_10_w_through_the_key_t_a3_36() {
        // T-A3-36 (Table A3-3, A3.4c; 0118): L = 10 000 mW as the persistent C-3 value on every band
        // and no session value (LIMIT_FWD_POWER 0). The limit in force the board gives the key
        // (fwd_power_in_force, p2.rs key_ctx) and the band's own limit (set_band_limits) carry it
        // to the forward-power row: with a mean-only detector SSB at 6 dB is held to a mean of
        // 2.5 W, CW to 10 W, AM to 2.5 W; the sample's own L is not used.
        use g7250_safety::limits::{Detector, FwdLimits, FwdWindow, Limits, ModeClass, Sample, Thresholds, id};
        struct Keys;
        impl g7250_safety::tx::RfActuator for Keys {
            fn unkey(&mut self) {}
        }
        impl Keyer for Keys {
            fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let mut m = map();
        m.set_persistent_fwd_power([10_000; record::TX_BANDS.len()]);
        assert_eq!((m.limit_fwd_power, m.fwd_power_in_force()), (0, 10_000), "the persistent value in force");
        let phase = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        for (class, cf, bound) in [(ModeClass::Ssb, 4_000u32, 2_500u32), (ModeClass::CwFm, 1_000, 10_000), (ModeClass::Am, 1_000, 2_500)] {
            let mut tx = TxCore::new(1, &measured_with_atu());
            let v = tx.token() ^ tx::ARM_MAGIC;
            let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
            assert_eq!(tx.write_tx_arm(v, &a, &mut Keys), tx::ArmOutcome::Armed);
            let mut path = KeyPath::new();
            path.set_closed_bands(0);
            path.set_band_limits([10_000; g7250_safety::keypath::TX_RANGES.len()]);
            path.pa_enable(true, &mut tx, &mut Keys);
            path.limits = Limits::new(Thresholds { fwd: Some(FwdLimits { detector: Detector::MeanOnly, p_ssb_mean_mw: 25_000, pep_margin_permille: 0 }), ..Thresholds::PENDING });
            let key = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, limit_mw: m.fwd_power_in_force(), class: Some(class), ..Default::default() };
            let r = g7250_safety::keypath::Requests { ptt: true, duc0: Some(phase(14_200_000)), ..Default::default() };
            path.on_high_priority(r, 0, &mut tx, &key, &mut Keys);
            assert!(path.keyed().is_some(), "{class:?}: keyed");
            let s = |t: u64, mean: u32| Sample { now_ms: t, fwd_window: Some(FwdWindow { mean_mw: mean, crest_x1000: Some(cf), ..Default::default() }), fwd_limit_mw: u32::MAX, ..Default::default() };
            let at = path.on_sample(s(100, bound), false, &mut tx, &mut Keys);
            assert_eq!(at.lower_drive & 1 << id::FWD_POWER, 0, "{class:?}: a mean of {bound} mW is taken");
            let over = path.on_sample(s(200, bound + 1), false, &mut tx, &mut Keys);
            assert_ne!(over.lower_drive & 1 << id::FWD_POWER, 0, "{class:?}: {} mW is reduced", bound + 1);
        }
    }

    /// Measured values with the ATU parameters (a simulated P-ATU-1), so the core can be armed.
    fn measured_with_atu() -> g7250_safety::tx::Measured {
        g7250_safety::tx::Measured {
            bias_words: Some([0, 0, 0]),
            drive_map: Some(()),
            power_detector: Some(()),
            swr_limits: Some(()),
            temperature: Some(()),
            supply: Some(()),
            rf_off: Some(()),
            tr_timing: Some(()),
            underrun_ms: Some(50),
            reset_ram_kept: Some(()),
            atu: Some(g7250_safety::tx::AtuParams { time_limit_ms: 10_000 }),
        }
    }

    #[test]
    fn atu_tune_retry_is_a_no_op_answered_with_atu_state_and_ant_select_while_keyed_is_keyed_a3_9b_b8_4() {
        // A3.9b item 1 and B8.4: an ATU_TUNE start while tuning is a no-op answered with the value
        // in force and ATU_STATE; a non-owner's ATU_TUNE is NOT_OWNER and starts nothing (B8.5);
        // ANT_SELECT while keyed (the tune keys) is KEYED (0099; A3.9). PLAN 22: these had no
        // register-level test.
        let mut m = map();
        m.ant = Some(AntParams { default: 1 });
        m.ant_select = 1;
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        // A board that keys when asked (the shared test Rf never does).
        struct KeysRf;
        impl g7250_safety::tx::RfActuator for KeysRf {
            fn unkey(&mut self) {}
        }
        impl Keyer for KeysRf {
            fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let mut rf = KeysRf;
        let mut path = KeyPath::new();
        // As the board sets it up: bands open, PA enabled by the owner's General packet.
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut rf);
        let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let key = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let mut send = |m: &mut RegMap, tx: &mut TxCore, owner: bool, p: &[Pair], now: u64| {
            let mut c = WriteCtx { from_owner: owner, busy: false, tx, rf: &mut rf, arm, key, path: &mut path, now };
            m.handle(&packet(p), &mut c)
        };
        // A non-owner, unarmed: NOT_OWNER, nothing starts.
        let a = send(&mut m, &mut tx, false, &[(ATU_TUNE, 1)], 0);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::NotOwner as u32));
        assert_ne!(m.atu_state, g7250_safety::keypath::ATU_TUNING as u32);
        // The owner arms, then starts a tune.
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send(&mut m, &mut tx, true, &[(TX_ARM, v)], 0);
        assert_eq!(a.pairs[0].1 & 0xF, 1, "armed: {:?}", a.pairs);
        let a = send(&mut m, &mut tx, true, &[(ATU_TUNE, 1)], 10);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "started: {:?}", a.pairs);
        assert_eq!(m.atu_state, g7250_safety::keypath::ATU_TUNING as u32);
        // A retry while tuning: a no-op, answered with ATU_TUNE in force and ATU_STATE.
        let a = send(&mut m, &mut tx, true, &[(ATU_TUNE, 1)], 20);
        assert_eq!(a.pairs.as_slice(), &[(ATU_TUNE, m.atu_tune), (ATU_STATE, g7250_safety::keypath::ATU_TUNING as u32)]);
        // ANT_SELECT while the tune keys: KEYED, the antenna stays.
        let a = send(&mut m, &mut tx, true, &[(ANT_SELECT, 2)], 30);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::Keyed as u32));
        assert_eq!((a.pairs[0], m.ant_select), ((ANT_SELECT, 1), 1));
        // Tune aborted (ATU_TUNE 0): unkeyed, then ANT_SELECT applies.
        let _ = send(&mut m, &mut tx, true, &[(ATU_TUNE, 0)], 40);
        let a = send(&mut m, &mut tx, true, &[(ANT_SELECT, 2)], 50);
        assert_eq!(a.pairs.as_slice(), &[(ANT_SELECT, 2)]);
    }

    /// An armed owner and a board that keys when asked (no tune started: a test that needs one
    /// keyed writes ATU_TUNE itself): the rig of the B7-B11 pass's keyed and armed rows.
    fn armed_and_keyed() -> (RegMap, TxCore, KeyPath) {
        let mut m = map();
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut KeysRf);
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], 0);
        assert_eq!(a.pairs[0].1 & 0xF, 1, "armed: {:?}", a.pairs);
        (m, tx, path)
    }

    struct KeysRf;
    impl g7250_safety::tx::RfActuator for KeysRf {
        fn unkey(&mut self) {}
    }
    impl Keyer for KeysRf {
        fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
            true
        }
        fn cw_element(&mut self, _on: bool) {}
        fn atu_step(&mut self, _now: u64) -> Option<bool> {
            None
        }
    }

    fn send_as(m: &mut RegMap, tx: &mut TxCore, path: &mut KeyPath, owner: bool, p: &[Pair], now: u64) -> Answer {
        let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let key = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let mut rf = KeysRf;
        let mut c = WriteCtx { from_owner: owner, busy: false, tx, rf: &mut rf, arm, key, path, now };
        m.handle(&packet(p), &mut c)
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_key_path_inhibit_refuses_the_arm_with_inhibited_through_the_register_map_t_b10_03() {
        // T-B10-03 (B10.2 item 3; LIMIT_INHIBIT): the board's ArmContext carries inhibit false
        // (p2.rs arm_ctx); the register map ORs the key path's live LIMIT_INHIBIT in at the arm
        // write (regmap.rs's TX_ARM arm). A measurement build's provisional thresholds (0105) put
        // T3 at 60 C: a PA at 70 C inhibits, and the arm gets INHIBITED (5). (Only the measurement
        // feature sets thresholds from outside g7250-safety; the suite runs it.)
        let mut m = map();
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        path.set_measurement(Some((5_000, 128)));
        let hot = g7250_safety::limits::Sample { now_ms: 0, pa_temp_mc: Some(70_000), ..Default::default() };
        path.on_sample(hot, false, &mut tx, &mut KeysRf);
        assert_ne!(path.limit_inhibit(), 0, "inhibited at 70 C");
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], 10);
        assert_eq!(a.pairs[0].1 & 0xF, 0, "not armed: {:?}", a.pairs);
        assert_eq!((tx.arm_state_reg() >> 8) & 0xFF, tx::ArmReject::Inhibited as u32, "INHIBITED");
        assert_eq!(tx.state(), tx::ArmState::Disarmed);
    }

    #[test]
    fn atu_tune_while_not_armed_is_refused_and_does_not_start_after_a_later_arm_t_b10_22() {
        // T-B10-22 (B10): ATU_TUNE = 1 while not armed: refused (WRITE_STATUS), nothing tuning;
        // after a later arm, still nothing starts until a new ATU_TUNE.
        let mut m = map();
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut KeysRf);
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(ATU_TUNE, 1)], 0);
        assert!(a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "refused: {:?}", a.pairs);
        assert_ne!(m.atu_state, g7250_safety::keypath::ATU_TUNING as u32);
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], 10);
        assert_eq!(a.pairs[0].1 & 0xF, 1, "armed");
        // Time driven (fw-m2's V2): the pass's tick and relay poll at 20, 100 and 1000 ms, each
        // with a register packet.
        let key = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        for t in [20u64, 100, 1_000] {
            path.tick(t, 500, 300_000, &mut tx, &mut KeysRf);
            path.poll_relays(t, &mut tx, &key, &mut KeysRf);
            let _ = send_as(&mut m, &mut tx, &mut path, true, &[(CAP_REQUEST, 1)], t);
            assert!(path.keyed().is_none(), "at {t}: not keyed");
            assert_eq!(path.atu_tune_in_force(), 0, "at {t}: not tuning");
            assert_ne!(m.atu_state, g7250_safety::keypath::ATU_TUNING as u32, "at {t}: nothing started");
        }
        // Positive control (fw-m2's K1): a new ATU_TUNE = 1 in this rig starts.
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(ATU_TUNE, 1)], 1_100);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "accepted: {:?}", a.pairs);
        assert_eq!(path.atu_tune_in_force(), 1, "a new ATU_TUNE starts");
    }

    #[test]
    fn a_cap_request_from_another_host_leaves_the_owners_arm_t_b4_05() {
        // T-B4-05 (B4): A armed; B's CAP_REQUEST is answered (the record) and A's arm and
        // TX_ARM_STATE stay as they were.
        let (mut m, mut tx, mut path) = armed_and_keyed();
        let before = tx.arm_state_reg();
        let a = send_as(&mut m, &mut tx, &mut path, false, &[(CAP_REQUEST, 1)], 100);
        assert!(a.record_sent, "B gets the record");
        assert_eq!((tx.state(), tx.arm_state_reg()), (tx::ArmState::Armed, before), "A's arm undisturbed");
    }

    #[test]
    fn a_non_owners_tx_arm_is_not_owner_and_leaves_the_owners_arm_state_and_last_reason_t_b8_09() {
        // T-B8-09 (B8): the owner's failed arm (a wrong token) is reported in TX_ARM_STATE only; a
        // non-owner's TX_ARM then gets WRITE_STATUS NOT_OWNER and leaves TX_ARM_STATE, its last
        // reject reason included, as it was; so does a non-owner's TX_ARM while the owner is armed.
        let mut m = map();
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        let wrong = tx.token() ^ tx::ARM_MAGIC ^ 1;
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, wrong)], 0);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "an owner's failed arm: TX_ARM_STATE only: {:?}", a.pairs);
        let failed = tx.arm_state_reg();
        assert_ne!((failed >> 8) & 0xFF, 0, "a reject reason");
        let right = tx.token() ^ tx::ARM_MAGIC;
        let a = send_as(&mut m, &mut tx, &mut path, false, &[(TX_ARM, right)], 10);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::NotOwner as u32));
        assert_eq!(tx.arm_state_reg(), failed, "TX_ARM_STATE and its last reason unchanged");
        let (mut m, mut tx, mut path) = armed_and_keyed();
        let armed = tx.arm_state_reg();
        let a = send_as(&mut m, &mut tx, &mut path, false, &[(TX_ARM, 0)], 10);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::NotOwner as u32));
        assert_eq!((tx.state(), tx.arm_state_reg()), (tx::ArmState::Armed, armed));
    }

    #[test]
    fn writing_0_to_limit_fwd_power_while_keyed_does_not_stop_rf_t_b8_20() {
        // T-B8-20 (B8.6): keyed (a tune), 10 000 mW then 0 written to LIMIT_FWD_POWER: the answer
        // carries the limit in force and RF is not stopped.
        let (mut m, mut tx, mut path) = armed_and_keyed();
        m.set_persistent_fwd_power([100_000u32; record::TX_BANDS.len()]);
        let _ = send_as(&mut m, &mut tx, &mut path, true, &[(ATU_TUNE, 1)], 10);
        assert!(path.keyed().is_some(), "the tune keys");
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(LIMIT_FWD_POWER, 10_000)], 20);
        assert_eq!(a.pairs.as_slice(), &[(LIMIT_FWD_POWER, 10_000)], "10 000 mW in force");
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(LIMIT_FWD_POWER, 0)], 30);
        // fw-m2's V3: the value, not only the pair. A 0 puts the persistent value back (T-A3-03):
        // 100 000 mW on every band here.
        assert_eq!(a.pairs.as_slice(), &[(LIMIT_FWD_POWER, 100_000)], "the limit in force answered");
        assert_eq!(m.read(LIMIT_FWD_POWER, &tx), Some(100_000), "and in force");
        assert!(path.keyed().is_some(), "RF not stopped");
    }

    #[test]
    fn limit_fwd_power_is_checked_against_the_loosest_band_and_answered_for_duc0s_band_0118_t_a3_78() {
        // 0118 (a), T-A3-78: C-3 at 50 W on 14 MHz, 100 W on every other band (50 MHz 0 W, its
        // built-in value until P-PWR-2, 0079). 80 000 mW is accepted; with DUC0 at 14.2 MHz the
        // answer and the limit in force are 50 000 mW, at 7.1 MHz 80 000 mW; 120 000 mW is
        // LOOSER_LIMIT. T-A3-03 and T-B8-20: a 0 answers the persistent value of DUC0's band,
        // else the loosest band's.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let mut per_band = [100_000u32; record::TX_BANDS.len()];
        per_band[4] = 50_000; // 14 MHz
        m.set_persistent_fwd_power(per_band);
        assert_eq!(m.fwd_loosest(), 100_000, "50 MHz at 0 W does not make every write looser");
        let mut rf = Rf;
        let mut path = KeyPath::new();
        let phase = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        let tune = |path: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, hz: u64| {
            let r = g7250_safety::keypath::Requests { duc0: Some(phase(hz)), ..Default::default() };
            path.on_high_priority(r, 0, tx, &KeyContext::default(), rf);
        };
        let send = |m: &mut RegMap, tx: &mut TxCore, path: &mut KeyPath, v: u32| {
            let mut c = WriteCtx { from_owner: true, busy: false, tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path, now: 0 };
            m.handle(&packet(&[(LIMIT_FWD_POWER, v)]), &mut c)
        };
        tune(&mut path, &mut tx, &mut rf, 14_200_000);
        let a = send(&mut m, &mut tx, &mut path, 80_000);
        assert_eq!(a.pairs.as_slice(), &[(LIMIT_FWD_POWER, 50_000)], "accepted; 14 MHz's limit in force");
        assert_eq!(m.read(LIMIT_FWD_POWER, &tx), Some(50_000));
        tune(&mut path, &mut tx, &mut rf, 7_100_000);
        let a = send(&mut m, &mut tx, &mut path, 80_000);
        assert_eq!(a.pairs.as_slice(), &[(LIMIT_FWD_POWER, 80_000)], "at 7.1 MHz the session value acts");
        let a = send(&mut m, &mut tx, &mut path, 120_000);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::LooserLimit as u32));
        assert_eq!(m.limit_fwd_power, 80_000, "unchanged");
        // T-B8-20: 0 returns to the persistent value: 7.1 MHz's 100 000 mW; at 14.2 MHz 50 000.
        let a = send(&mut m, &mut tx, &mut path, 0);
        assert_eq!(a.pairs.as_slice(), &[(LIMIT_FWD_POWER, 100_000)]);
        tune(&mut path, &mut tx, &mut rf, 14_200_000);
        assert_eq!(send(&mut m, &mut tx, &mut path, 0).pairs.as_slice(), &[(LIMIT_FWD_POWER, 50_000)]);
        // DUC0 outside every TX range: the session value in force, after a 0 the loosest band's.
        tune(&mut path, &mut tx, &mut rf, 5_000_000);
        assert_eq!(send(&mut m, &mut tx, &mut path, 0).pairs.as_slice(), &[(LIMIT_FWD_POWER, 100_000)]);
        assert_eq!(send(&mut m, &mut tx, &mut path, 30_000).pairs.as_slice(), &[(LIMIT_FWD_POWER, 30_000)]);
        // The persistent values tightened below the session value on every band: it returns.
        m.set_persistent_fwd_power([20_000; record::TX_BANDS.len()]);
        assert_eq!((m.limit_fwd_power, m.fwd_power_in_force()), (0, 20_000));
        // C-3 lost (0 W on every band): every write above 0 is looser.
        m.set_persistent_fwd_power([0; record::TX_BANDS.len()]);
        let a = send(&mut m, &mut tx, &mut path, 1);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::LooserLimit as u32));
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn under_the_measurement_flag_limit_fwd_power_at_50_mhz_answers_the_key_path_s_limit_0128() {
        // Spec 0e4cb997 (Annex P "Measurement build"; 0118, Table B8-2): the answer and the echo
        // carry the limit in force for DUC0's band; at 50 MHz under the flag, with no C-3 limit
        // stored, that is the lower of the flag's cap and the session value, not the persistent
        // 0 W; with a stored C-3 0 it is 0. The write check is unchanged (the loosest band's
        // persistent value).
        use g7250_proto::mgmt::payload::Config;
        let enc = |c: &Config| {
            let mut b = [0u8; 256];
            let n = c.encode(&mut b).unwrap();
            b[..n].to_vec()
        };
        let f = Some((5_000u32, 25u8));
        let phase = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        for (c3_50, want_0, want_3000) in [(None, 5_000, 3_000), (Some(0), 0, 0)] {
            let mut c = Config::factory();
            c.band_limit[9] = c3_50;
            let cfg = enc(&c);
            let mut m = map();
            let mut tx = TxCore::new(1, &MEASURED);
            let mut path = KeyPath::new();
            // As the board sets them (net.rs, measurement::sync).
            m.set_persistent_fwd_power(record::band_limits_mw(&cfg));
            path.set_measurement(f);
            path.set_band_limits(crate::mgmt::write::key_band_limits(&cfg, f));
            path.set_closed_bands(crate::mgmt::write::closed_by_limits(&cfg, f));
            let r = g7250_safety::keypath::Requests { duc0: Some(phase(50_100_000)), ..Default::default() };
            path.on_high_priority(r, 0, &mut tx, &KeyContext::default(), &mut Rf);
            let mut send = |v: u32| {
                let mut w = WriteCtx { from_owner: true, busy: false, tx: &mut tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path: &mut path, now: 0 };
                m.handle(&packet(&[(LIMIT_FWD_POWER, v)]), &mut w)
            };
            assert_eq!(send(0).pairs.as_slice(), &[(LIMIT_FWD_POWER, want_0)], "C-3 at 50 MHz {c3_50:?}: the cap");
            assert_eq!(send(3_000).pairs.as_slice(), &[(LIMIT_FWD_POWER, want_3000)], "C-3 at 50 MHz {c3_50:?}: the session value under the cap");
            assert_eq!(send(9_000).pairs.as_slice(), &[(LIMIT_FWD_POWER, want_0)], "accepted against the loosest band; the cap in force");
            assert_eq!(m.fwd_loosest(), 100_000, "the write check is unchanged");
            // The flag cleared: 50 MHz at its persistent 0 W again.
            path.set_measurement(None);
            path.set_band_limits(crate::mgmt::write::key_band_limits(&cfg, None));
            let mut w = WriteCtx { from_owner: true, busy: false, tx: &mut tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path: &mut path, now: 0 };
            assert_eq!(m.handle(&packet(&[(LIMIT_FWD_POWER, 0)]), &mut w).pairs.as_slice(), &[(LIMIT_FWD_POWER, 0)]);
        }
    }

    #[test]
    fn an_arm_needs_the_watchdog_written_set_in_a_general_packet_of_the_session_t_b5_07_t_b5_14() {
        // B5.6 (T-B5-07, -14): before any General packet (watchdog_written None) and with byte 38
        // bit [0] clear (Some(false)) the arm is WATCHDOG_DISABLED (3); written set, it arms.
        for (written, armed) in [(None, false), (Some(false), false), (Some(true), true)] {
            let mut m = map();
            let mut tx = TxCore::new(1, &measured_with_atu());
            m.tx_mode_class = 1;
            m.watchdog_written = written;
            let v = tx.token() ^ tx::ARM_MAGIC;
            let a = run(&mut m, &mut tx, true, &[(TX_ARM, v)]);
            assert_eq!(a.pairs[0].0, TX_ARM_STATE);
            if armed {
                assert_eq!(a.pairs[0].1 & 0xF, 1, "{written:?}: armed");
            } else {
                assert_eq!((a.pairs[0].1 & 0xF, a.pairs[0].1 >> 8 & 0xFF), (0, g7250_safety::tx::ArmReject::WatchdogDisabled as u32), "{written:?}");
            }
        }
    }

    #[test]
    fn a_non_owners_tx_arm_is_not_owner_and_keeps_the_owners_reject_reason_an_owners_refusal_is_in_tx_arm_state_only_t_b8_09() {
        // T-B8-09 (B8.4): the owner's failed precondition is reported in TX_ARM_STATE only, no
        // WRITE_STATUS; a non-owner's TX_ARM gets WRITE_STATUS NOT_OWNER and leaves the owner's
        // TX_ARM_STATE, its last reject reason included, unchanged.
        let mut m = map();
        let mut tx = TxCore::new(1, &measured_with_atu());
        m.tx_mode_class = 0; // no mode class: NO_MODE_CLASS
        m.watchdog_written = Some(true);
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = run(&mut m, &mut tx, true, &[(TX_ARM, v)]);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "TX_ARM_STATE only: {:?}", a.pairs);
        let owners = tx.arm_state_reg();
        assert_eq!(owners >> 8 & 0xFF, g7250_safety::tx::ArmReject::NoModeClass as u32);
        let a = run(&mut m, &mut tx, false, &[(TX_ARM, v)]);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::NotOwner as u32));
        assert_eq!(tx.arm_state_reg(), owners, "the owner's TX_ARM_STATE unchanged");
    }

    #[test]
    fn a_write_to_tx_arm_token_is_not_owner_or_read_only_with_the_token_and_changes_nothing_t_b8_15() {
        // T-B8-15 (B8.4a): a non-owner's write: the current token and NOT_OWNER; the owner's: the
        // token and READ_ONLY; neither changes it. WRITE_STATUS: [31:16] the address, [15:8] the
        // reject counter, [7:0] the reason.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let token = tx.token();
        let a = run(&mut m, &mut tx, false, &[(TX_ARM_TOKEN, 1)]);
        assert_eq!(a.pairs[0], (TX_ARM_TOKEN, token));
        assert_eq!(a.pairs[1], (WRITE_STATUS, (TX_ARM_TOKEN as u32) << 16 | 1 << 8 | WriteReject::NotOwner as u32));
        let a = run(&mut m, &mut tx, true, &[(TX_ARM_TOKEN, 1)]);
        assert_eq!(a.pairs[0], (TX_ARM_TOKEN, token));
        assert_eq!(a.pairs[1], (WRITE_STATUS, (TX_ARM_TOKEN as u32) << 16 | 2 << 8 | WriteReject::ReadOnly as u32));
        assert_eq!(tx.token(), token, "unchanged");
    }

    #[test]
    fn during_an_update_cap_request_is_still_answered_and_tx_arm_is_busy_with_the_arm_state_unchanged_t_a1_23() {
        // T-A1-23 (A1.8; B8.4): after UPDATE_BEGIN a CAP_REQUEST is still answered with the whole
        // record; a TX_ARM write gets BUSY in WRITE_STATUS (BUSY first) and TX_ARM_STATE stays.
        let mut m = map();
        let mut tx = TxCore::new(1, &measured_with_atu());
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut rf = Rf;
        let mut path = KeyPath::new();
        let mut send = |m: &mut RegMap, tx: &mut TxCore, owner: bool, p: &[Pair]| {
            let mut c = WriteCtx { from_owner: owner, busy: true, tx, rf: &mut rf, arm: ArmContext { run: true, level1_active: true, ..Default::default() }, key: KeyContext::default(), path: &mut path, now: 0 };
            m.handle(&packet(p), &mut c)
        };
        let a = send(&mut m, &mut tx, false, &[(CAP_REQUEST, 1)]);
        assert!(a.record_sent);
        assert_eq!((a.pairs[0], a.pairs.len()), ((CAP_REQUEST, 1), 1 + record::LEN));
        let before = tx.arm_state_reg();
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send(&mut m, &mut tx, true, &[(TX_ARM, v)]);
        assert_eq!(a.pairs.iter().find(|p| p.0 == WRITE_STATUS).map(|p| p.1 & 0xFF), Some(WriteReject::Busy as u32));
        assert_eq!((tx.arm_state_reg(), tx.state()), (before, tx::ArmState::Disarmed), "the arm state unchanged");
    }

    #[test]
    fn after_a_takeover_the_session_limits_read_the_persistent_values_t_a2_08() {
        // T-A2-08 (A2; A3.6): A's session limits (LIMIT_TX_TIME 5 s, LIMIT_FWD_POWER 10 W) end
        // with A's session: after a takeover the limits in force are the persistent values
        // (60 s; 80 W on every band), as are TX_MODE_CLASS 0 and KEYED_TIMEOUT 500 ms (T-A3-74).
        let mut m = map();
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        m.set_persistent_tx_time(60_000);
        m.set_persistent_fwd_power([80_000u32; record::TX_BANDS.len()]);
        let a = run(&mut m, &mut tx, true, &[(LIMIT_TX_TIME, 5_000), (LIMIT_FWD_POWER, 10_000), (TX_MODE_CLASS, 3), (KEYED_TIMEOUT, 300)]);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "A's limits accepted: {:?}", a.pairs);
        assert_eq!((m.read(LIMIT_TX_TIME, &tx), m.read(LIMIT_FWD_POWER, &tx)), (Some(5_000), Some(10_000)), "A's in force");
        assert_eq!((m.read(TX_MODE_CLASS, &tx), m.read(KEYED_TIMEOUT, &tx)), (Some(3), Some(300)), "A's in force");
        end_session(&mut m, &mut tx, &mut path, EndDrop::Takeover, &mut KeysRf);
        assert_eq!(m.read(LIMIT_TX_TIME, &tx), Some(60_000), "the persistent maximum TX time");
        assert_eq!(m.read(LIMIT_FWD_POWER, &tx), Some(80_000), "the persistent forward power");
        assert_eq!((m.read(TX_MODE_CLASS, &tx), m.read(KEYED_TIMEOUT, &tx)), (Some(0), Some(500)));
    }

    #[test]
    fn after_a_watchdog_end_and_a_takeover_the_next_owner_finds_table_a3_4_in_force_and_no_ptt_keys_before_pa_enable_t_a3_74() {
        // T-A3-74, its unkeyed half (A3.6a, Table A3-4), through the board's shared session end
        // (end_session): the owner sets PA enable, a mode class and a keyed timeout; after a
        // session end by the watchdog, and after a takeover, the registers read TX_STATE bit 4 = 1
        // (PA enable cleared), TX_MODE_CLASS 0 and KEYED_TIMEOUT 500 ms, and a PTT edge of the
        // next owner, armed, before it sets PA enable again asks the keyer for nothing, even with
        // a key context that says PA enabled. The keyed half (the edge keys once PA enable is set
        // again) is the key path's test of the same id.
        #[derive(Default)]
        struct Counting {
            keys: u32,
        }
        impl g7250_safety::tx::RfActuator for Counting {
            fn unkey(&mut self) {}
        }
        impl Keyer for Counting {
            fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
                self.keys += 1;
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let arm_ctx = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let key_ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, limit_mw: u32::MAX, ..Default::default() };
        let ptt = |on: bool| g7250_safety::keypath::Requests { ptt: on, ..Default::default() };
        for drop in [EndDrop::Reason(tx::DropReason::Watchdog), EndDrop::Takeover] {
            let mut m = map();
            let mut tx = TxCore::new(1, &measured_with_atu());
            let mut path = KeyPath::new();
            let mut rf = Counting::default();
            path.set_closed_bands(0);
            path.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
            m.watchdog_written = Some(true);
            // The ended session's settings, none of them the session-start value.
            path.pa_enable(true, &mut tx, &mut rf);
            run(&mut m, &mut tx, true, &[(TX_MODE_CLASS, 3), (KEYED_TIMEOUT, 300)]);
            m.tx_state = path.tx_state();
            assert_eq!((m.read(TX_STATE, &tx).unwrap() & 0x10, m.read(TX_MODE_CLASS, &tx), m.read(KEYED_TIMEOUT, &tx)), (0, Some(3), Some(300)), "{drop:?}: set before the end");
            end_session(&mut m, &mut tx, &mut path, drop, &mut rf);
            assert_eq!(m.read(TX_STATE, &tx).unwrap() & 0x10, 0x10, "{drop:?}: PA enable cleared");
            assert_eq!(m.read(TX_MODE_CLASS, &tx), Some(0), "{drop:?}");
            assert_eq!(m.read(KEYED_TIMEOUT, &tx), Some(500), "{drop:?}");
            // The next owner arms and sends a PTT edge before it sets PA enable again.
            let v = tx.token() ^ tx::ARM_MAGIC;
            assert_eq!(tx.write_tx_arm(v, &arm_ctx, &mut rf), tx::ArmOutcome::Armed, "{drop:?}: the next owner's arm");
            path.on_high_priority(ptt(false), 100, &mut tx, &key_ctx, &mut rf);
            path.on_high_priority(ptt(true), 110, &mut tx, &key_ctx, &mut rf);
            assert_eq!((rf.keys, path.keyed()), (0, None), "{drop:?}: no key before PA enable is set again");
            assert_eq!(path.tx_state() & 0x11, 0x10, "{drop:?}: not keyed, PA enable still cleared");
        }
    }

    #[test]
    fn a_tx_mode_class_write_while_keyed_unkeys_first_then_applies_and_the_value_in_force_changes_nothing_t_b10_27() {
        // T-B10-27 (B10.3; A3.9c): keyed, a TX_MODE_CLASS write of the value in force changes
        // nothing (still keyed, the class as it was); another value unkeys first (reason 10, the
        // arm kept) and then applies. The steps are the board's after a register packet (p2.rs):
        // the write, then the key path's mode_class_changed when the class reads otherwise.
        let mut m = map();
        m.watchdog_written = Some(true);
        m.tx_mode_class = 1;
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut KeysRf);
        let v = tx.token() ^ tx::ARM_MAGIC;
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], 0);
        assert_eq!(a.pairs[0].1 & 0xF, 1, "armed: {:?}", a.pairs);
        let key = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        path.on_high_priority(g7250_safety::keypath::Requests { ptt: true, ..Default::default() }, 10, &mut tx, &key, &mut KeysRf);
        assert!(path.keyed().is_some(), "keyed");
        // The register map's part (the board's compare and order are pinned in forbidden.rs:
        // p2.rs register_packet reads the class before the dispatch, calls mode_class_changed
        // only when it reads otherwise, then queues TX_STATE, then sends the answer).
        // The value in force: the class does not change, so the board's compare calls nothing.
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_MODE_CLASS, 1)], 20);
        assert!(!a.pairs.iter().any(|p| p.0 == WRITE_STATUS), "accepted: {:?}", a.pairs);
        assert_eq!(m.tx_mode_class, 1, "the value in force: the class unchanged");
        assert!(path.keyed().is_some(), "still keyed");
        // Another value: stored and answered; the key path still keyed until the board's call.
        let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_MODE_CLASS, 3)], 30);
        assert!(a.pairs.contains(&(TX_MODE_CLASS, 3)), "answered with the new class: {:?}", a.pairs);
        assert_eq!(m.tx_mode_class, 3);
        assert!(path.keyed().is_some(), "the map alone unkeys nothing");
        // The board's step in the same pass, before TX_STATE is queued and the answer sent: unkey
        // (reason 10, arm kept). No RF ran under class 3: the key path never keyed with it.
        assert!(path.mode_class_changed(&mut tx, &mut KeysRf), "unkeyed");
        m.tx_state = path.tx_state();
        assert!(path.keyed().is_none());
        assert_eq!(m.read(TX_STATE, &tx).map(|s| s >> 16 & 0xFF), Some(g7250_safety::keypath::UnkeyReason::ModeClass as u32), "reason 10");
        assert_eq!(tx.state(), tx::ArmState::Armed, "the arm kept");
        assert_eq!(m.read(TX_MODE_CLASS, &tx), Some(3), "then in force");
        // Control: with nothing keyed, the call unkeys nothing.
        assert!(!path.mode_class_changed(&mut tx, &mut KeysRf), "nothing keyed: no unkey");
    }

    #[test]
    fn unkeyed_a_tx_mode_class_write_leaves_tx_state_as_it_was_and_only_another_value_reads_back_changed_t_a3_77() {
        // T-A3-77, its unkeyed half (A3.9c): unkeyed, a TX_MODE_CLASS write of the value in force
        // reads back unchanged and leaves TX_STATE as it was; a write of another value reads back
        // changed, and TX_STATE is still as it was (nothing was keyed, so no unkey reason). The
        // steps are the board's after a register packet (p2.rs): the write, then the key path's
        // mode_class_changed when the class reads otherwise, then TX_STATE from the key path.
        let mut m = map();
        let mut tx = TxCore::new(1, &MEASURED);
        let mut path = KeyPath::new();
        path.set_closed_bands(0);
        path.pa_enable(true, &mut tx, &mut Rf);
        m.watchdog_written = Some(true);
        let write = |m: &mut RegMap, tx: &mut TxCore, path: &mut KeyPath, v: u32| {
            let before = m.tx_mode_class;
            let mut c = WriteCtx { from_owner: true, busy: false, tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path, now: 0 };
            m.handle(&packet(&[(TX_MODE_CLASS, v)]), &mut c);
            if m.tx_mode_class != before {
                assert!(!path.mode_class_changed(tx, &mut Rf), "unkeyed: nothing was keyed");
            }
            m.tx_state = path.tx_state();
        };
        write(&mut m, &mut tx, &mut path, 2);
        let state = m.read(TX_STATE, &tx);
        assert_eq!((m.read(TX_MODE_CLASS, &tx), state.map(|s| s & 1)), (Some(2), Some(0)), "class 2, unkeyed");
        write(&mut m, &mut tx, &mut path, 2);
        assert_eq!((m.read(TX_MODE_CLASS, &tx), m.read(TX_STATE, &tx)), (Some(2), state), "the value in force: unchanged, TX_STATE as it was");
        write(&mut m, &mut tx, &mut path, 3);
        assert_eq!((m.read(TX_MODE_CLASS, &tx), m.read(TX_STATE, &tx)), (Some(3), state), "another value: reads back changed, TX_STATE as it was");
    }

    #[test]
    fn a_lower_limit_fwd_power_written_to_the_register_lowers_the_drive_given_at_the_next_key_t_a3_71() {
        // T-A3-71 (c), its host part (A3.4; 0085 (a); 0118): a LIMIT_FWD_POWER write goes through
        // the register map to the limit in force (fwd_power_in_force, the L of the board's key
        // context, p2.rs), and at the next key the key path gives the keyer the drive P-PWR-1 maps
        // that L to, never more: lower after a lower value, only from the next key on, and back
        // after a 0. A test map (not a measured one): 25 W at drive 128, 100 W at 255; DUC0 at
        // 7.1 MHz (persistent 100 W), TX_MODE_CLASS 2 (CW/FM), host drive 255.
        #[derive(Default)]
        struct Drives {
            keys: u32,
            drives: std::vec::Vec<u8>,
        }
        impl g7250_safety::tx::RfActuator for Drives {
            fn unkey(&mut self) {}
        }
        impl Keyer for Drives {
            fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
                self.keys += 1;
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
            fn drive_level(&mut self, level: u8) {
                self.drives.push(level);
            }
        }
        use g7250_safety::keypath::{Requests, TX_RANGES};
        let p_pwr_1 = g7250_safety::drive::DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
        let mut m = map();
        let mut tx = TxCore::new(1, &measured_with_atu());
        let mut path = KeyPath::new();
        let mut rf = Drives::default();
        path.set_closed_bands(0);
        path.set_band_limits([u32::MAX; TX_RANGES.len()]);
        path.set_drive_maps(Some([Some(p_pwr_1); TX_RANGES.len()]));
        path.pa_enable(true, &mut tx, &mut rf);
        let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let v = tx.token() ^ tx::ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &arm, &mut rf), tx::ArmOutcome::Armed);
        let write = |m: &mut RegMap, tx: &mut TxCore, path: &mut KeyPath, a: u16, v: u32| {
            let mut c = WriteCtx { from_owner: true, busy: false, tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path, now: 0 };
            m.handle(&packet(&[(a, v)]), &mut c)
        };
        // The board's key context (p2.rs key_context): L is the register map's limit in force.
        let key_ctx = |m: &RegMap| KeyContext {
            freq_in_range: true,
            rf_path_ready: true,
            pa_enabled: true,
            mode_class_declared: m.tx_mode_class != 0,
            limit_mw: m.fwd_power_in_force(),
            class: (m.tx_mode_class == 2).then_some(g7250_safety::limits::ModeClass::CwFm),
            ..Default::default()
        };
        let hp = |on: bool| Requests { ptt: on, duc0: Some(((7_100_000u64 << 32) / 122_880_000) as u32), drive: Some(255), ..Default::default() };
        assert_eq!(write(&mut m, &mut tx, &mut path, TX_MODE_CLASS, 2).pairs.as_slice(), &[(TX_MODE_CLASS, 2)]);
        // No session value: L is the persistent 100 W, full drive.
        path.on_high_priority(hp(true), 0, &mut tx, &key_ctx(&m), &mut rf);
        assert_eq!((rf.keys, path.keyed(), rf.drives.last().copied()), (1, Some(g7250_safety::tx::Source::Ptt), Some(255)), "L 100 W");
        path.on_high_priority(hp(false), 20, &mut tx, &key_ctx(&m), &mut rf);
        // LIMIT_FWD_POWER 25 W: the next key gets the drive of 25 W.
        assert_eq!(write(&mut m, &mut tx, &mut path, LIMIT_FWD_POWER, 25_000).pairs.as_slice(), &[(LIMIT_FWD_POWER, 25_000)]);
        assert_eq!(m.fwd_power_in_force(), 25_000);
        path.on_high_priority(hp(true), 40, &mut tx, &key_ctx(&m), &mut rf);
        assert_eq!((rf.keys, rf.drives.last().copied(), path.drive_in_force()), (2, Some(128), 128), "L 25 W");
        // LIMIT_FWD_POWER 5 W while keyed: accepted; the cap is set at a key, so the drive of this
        // transmission stays (the forward-power row's closed loop bounds it meanwhile, 0085 "at
        // every key"); the next key gets the drive of 5 W.
        assert_eq!(write(&mut m, &mut tx, &mut path, LIMIT_FWD_POWER, 5_000).pairs.as_slice(), &[(LIMIT_FWD_POWER, 5_000)]);
        assert_eq!((path.keyed(), path.drive_in_force()), (Some(g7250_safety::tx::Source::Ptt), 128), "not before the next key");
        path.on_high_priority(hp(false), 60, &mut tx, &key_ctx(&m), &mut rf);
        path.on_high_priority(hp(true), 80, &mut tx, &key_ctx(&m), &mut rf);
        let d = rf.drives.last().copied().unwrap();
        assert_eq!((rf.keys, d, path.drive_in_force()), (3, p_pwr_1.max_drive_for(5_000), d), "L 5 W");
        assert!(d < 128 && p_pwr_1.power_mw(d) <= 5_000 && p_pwr_1.power_mw(d + 1) > 5_000, "drive {d}");
        // LIMIT_FWD_POWER 0: back to the persistent 100 W at the next key.
        path.on_high_priority(hp(false), 100, &mut tx, &key_ctx(&m), &mut rf);
        assert_eq!(write(&mut m, &mut tx, &mut path, LIMIT_FWD_POWER, 0).pairs.as_slice(), &[(LIMIT_FWD_POWER, 100_000)]);
        path.on_high_priority(hp(true), 120, &mut tx, &key_ctx(&m), &mut rf);
        assert_eq!((rf.keys, rf.drives.last().copied()), (4, Some(255)), "L back to 100 W");
    }

    /// The older code left unjudged by the mutation sweep on a7fec969 (fw-m3, 12 Dec;
    /// .work/reports/sweep-a7fec969.txt): regmap.rs's ATU_TUNE answer, the arm confirmation and
    /// FAULT_CLEAR's gone mask.
    mod sweep_older {
        use super::*;

        fn key_ctx() -> KeyContext {
            KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, limit_mw: u32::MAX, ..Default::default() }
        }

        /// The owner arms through the register map at `at` (a board that keys when asked).
        fn armed_at(at: u64) -> (RegMap, TxCore, KeyPath) {
            let mut m = map();
            m.watchdog_written = Some(true);
            m.tx_mode_class = 1;
            let mut tx = TxCore::new(1, &measured_with_atu());
            let mut path = KeyPath::new();
            path.set_closed_bands(0);
            path.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
            path.pa_enable(true, &mut tx, &mut KeysRf);
            let v = tx.token() ^ tx::ARM_MAGIC;
            let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], at);
            assert_eq!(a.pairs[0].1 & 0xF, 1, "armed: {:?}", a.pairs);
            (m, tx, path)
        }

        fn ptt(path: &mut KeyPath, tx: &mut TxCore, on: bool, now: u64) -> Option<g7250_safety::tx::Source> {
            let r = g7250_safety::keypath::Requests { ptt: on, ..Default::default() };
            path.on_high_priority(r, now, tx, &key_ctx(), &mut KeysRf);
            path.keyed()
        }

        #[test]
        fn an_accepted_atu_tune_start_answers_the_value_in_force_alone_b8_4() {
            // regmap.rs:561 (`a == ATU_TUNE && ans.atu_noop`): only the no-op answer carries
            // ATU_STATE as well (A3.9b item 1; T-B10-31); a start that is accepted answers with
            // ATU_TUNE in force alone (B8.4).
            let (mut m, mut tx, mut path) = armed_at(0);
            let a = send_as(&mut m, &mut tx, &mut path, true, &[(ATU_TUNE, 1)], 10);
            assert_eq!(m.atu_state, g7250_safety::keypath::ATU_TUNING as u32, "started");
            assert_eq!(a.pairs.as_slice(), &[(ATU_TUNE, m.atu_tune)]);
        }

        #[test]
        fn the_arm_confirmation_is_t_ref_of_the_10_ms_edge_rule_and_a_repeated_arm_is_none_b11_6a() {
            // regmap.rs:591 (`self.armed && !was_armed`): with no packet of the session at PTT 1,
            // t_ref is the latest arm confirmation (B11.6a; 0022 "Chosen rule"). An edge 5 ms
            // after the arm does not key; 10 ms after it does.
            let (_m, mut tx, mut path) = armed_at(1_000);
            assert_eq!(ptt(&mut path, &mut tx, true, 1_005), None, "5 ms after the arm confirmation");
            let (_m, mut tx, mut path) = armed_at(1_000);
            assert_eq!(ptt(&mut path, &mut tx, true, 1_010), Some(g7250_safety::tx::Source::Ptt), "10 ms after it");
            // A TX_ARM with the right token while armed is a no-op (B10.2), no new confirmation:
            // t_ref stays at the arm, and an edge 5 ms after the repeat keys.
            let (mut m, mut tx, mut path) = armed_at(1_000);
            let v = tx.token() ^ tx::ARM_MAGIC;
            let a = send_as(&mut m, &mut tx, &mut path, true, &[(TX_ARM, v)], 1_020);
            assert_eq!((a.pairs[0].1 & 0xF, a.arm_changed), (1, false), "still armed, nothing changed: {:?}", a.pairs);
            assert_eq!(ptt(&mut path, &mut tx, true, 1_025), Some(g7250_safety::tx::Source::Ptt), "t_ref is the arm at 1000");
        }

        #[test]
        fn fault_clears_gone_mask_names_class_1_codes_only_a3_5() {
            // regmap.rs:623 (`_ => false`): the board clears its latch by the map's judgement
            // (FaultCleared); a code that is not class 1 is never judged gone (A3.5 "Clearing":
            // class 2 latched until reset; Table B8-3).
            use g7250_safety::fault::{class_of, code::WDT_RESET_AT_START};
            let mut m = map();
            let mut tx = TxCore::new(1, &MEASURED);
            m.faults.raise_counted(WDT_RESET_AT_START, 1_000, 1);
            let _ = run_at(&mut m, &mut tx, true, &[(FAULT_CLEAR, 17)], 11_000);
            let fc = m.fault_cleared.expect("cleared");
            let class_1 = (1..32u8).filter(|&c| class_of(c) == 1).fold(0u32, |k, c| k | 1 << c);
            assert_eq!(fc.gone_mask & !class_1, 0, "gone mask {:#x}", fc.gone_mask);
            assert!(fc.gone(WDT_RESET_AT_START));
        }
    }
}
