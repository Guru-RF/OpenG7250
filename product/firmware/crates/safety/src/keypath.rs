// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Network key path of level 1 (spec B10.1, B10.5, B10.5a, B10.5b, B10.6, B10.10, A3.1a,
//! A3.9c): TX request edges from the owner's High Priority packets, CWX through the keyer with
//! break-in set (own transmission, hang delay) or clear (elements inside the owner's PTT
//! transmission), the DUC-specific settings (deferred while keyed), the keyed timeout, the CWX
//! key-down cap, the maximum continuous TX time, the unkeys for PA enable cleared and a mode
//! class change, and the `TX_STATE` register (Table B8-2).
//!
//! The lock stays in the types: a key needs a [`KeyPermit`] from [`TxCore::tx_request`], which
//! needs a [`crate::tx::Calibration`], which this build cannot make. Every request edge is
//! therefore refused with `NOT_CALIBRATED` and not latched, nothing keys, `TX_STATE` bit 0 stays
//! 0, and neither [`Keyer::key`] nor [`Keyer::cw_element`] is ever called (B10 intro; 0035,
//! 0036).
//!
//! Not in this module yet: the DUC FIFO and its underrun check (B10.5; with CW selected and
//! break-in clear it is waived and DUC I&Q dropped, B10.5b item 2.3), the TX frequency and
//! RF-path checks of A3.9, the ATU tune cycle (A3.9b). KEY keys nothing in v1.0 (0030; [`crate::cw`]).

use crate::cw::{Clamped, CwKeyer, DucSettings};
use crate::tx::{ArmReject, ArmState, KeyContext, KeyPermit, Refusal, RfActuator, Source, TxCore, WriteReject};

/// `TX_STATE` [23:16], last unkey reason (Table B8-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum UnkeyReason {
    Released = 1,
    KeyedTimeout = 2,
    Underrun = 3,
    Limit = 4,
    ArmDropped = 5,
    Retune = 6,
    PaDisabled = 7,
    CwxCap = 9,
    ModeClass = 10,
    /// An ATU tune cycle ended by itself, tuned or failed (A3.9b item 6; 0047).
    AtuEnded = 11,
}

/// Limit id `LIMIT_TX_TIME` (Table B8-3), `TX_STATE` [31:24] with reason 4.
pub const LIMIT_TX_TIME_ID: u8 = 7;
/// Limit id `LIMIT_TX_FREQ` (Table B8-3).
pub const LIMIT_TX_FREQ_ID: u8 = 1;
/// Limit id `LIMIT_ATU_TIME` (Table B8-3).
pub const LIMIT_ATU_TIME_ID: u8 = 8;
/// A repeated `ATU_TUNE` = 1 within this time after a cycle ended is a no-op (A3.9b item 1).
pub const ATU_REPEAT_MS: u64 = 2000;

/// `ATU_STATE` (Table B8-2).
pub const ATU_BYPASS: u8 = 0;
/// `ATU_STATE` 1: in line (0100: `ATU_MODE` = 1).
pub const ATU_IN_LINE: u8 = 1;
pub const ATU_TUNING: u8 = 2;
pub const ATU_TUNED: u8 = 3;
pub const ATU_FAILED: u8 = 4;
pub const ATU_UNKNOWN: u8 = 5;

/// What one sensor sample asked for ([`KeyPath::on_sample`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SampleResult {
    /// `TX_STATE` or `LIMIT_STATUS` changed: push them (event registers).
    pub changed: bool,
    /// Enter the fault state with this code (A3.5).
    pub fault: Option<u8>,
    /// A fixed forward-power cap (SWR, PA temperature), mW.
    pub cap_mw: Option<u32>,
    /// Limits asking for a lower drive (forward power, supply), a bit per limit id.
    pub lower_drive: u16,
}

/// What an accepted `ATU_TUNE` write did (A3.9b item 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtuWrite {
    /// 1: a cycle started (TX source 4, `ATU_STATE` 2).
    Started,
    /// 1 while a cycle runs or within 2 s after the last: answered with the value in force and
    /// `ATU_STATE`, no cycle starts.
    NoOp,
    /// 0 while a cycle runs: aborted, unkeyed, `ATU_STATE` 4.
    Aborted,
    /// 0 while none runs: no effect.
    Nothing,
}

/// The transmit ranges of region 0 (Table A3-0), Hz, inclusive; the record's `tx_band` entries
/// (B4.8) are the same ranges. Until the filter plan is known each entry is its own RF-path
/// state (A3.1b, A3.9; P-RF-1, HIS-07).
pub const TX_RANGES: [(u32, u32); 10] = [
    (1_800_000, 2_000_000),
    (3_500_000, 3_900_000),
    (7_000_000, 7_200_000),
    (10_100_000, 10_150_000),
    (14_000_000, 14_350_000),
    (18_068_000, 18_168_000),
    (21_000_000, 21_450_000),
    (24_890_000, 24_990_000),
    (28_000_000, 29_700_000),
    (50_000_000, 54_000_000),
];

/// The virtual DSP clock of the phase words (B3.8).
pub const DSP_CLOCK_HZ: u64 = 122_880_000;

/// A phase word of the High Priority frequency fields, in Hz (B3.8).
pub fn phase_to_hz(w: u32) -> u64 {
    (w as u64 * DSP_CLOCK_HZ) >> 32
}

/// The transmit ranges of a region (A1.6 C-6). This version has region 0 only (0039); any other
/// value, which management refuses with status 48, has no range, so nothing keys.
pub fn tx_ranges(region: u8) -> &'static [(u32, u32)] {
    match region {
        0 => &TX_RANGES,
        _ => &[],
    }
}

/// The RF-path state a TX frequency needs in a region: the index of its transmit range, `None`
/// outside every range (A3.1b, A3.9; Table A3-2 `LIMIT_TX_FREQ`).
pub fn tx_state_in(region: u8, hz: u64) -> Option<usize> {
    tx_ranges(region).iter().position(|&(lo, hi)| (lo as u64..=hi as u64).contains(&hz))
}

/// [`tx_state_in`] for region 0.
pub fn tx_state_of(hz: u64) -> Option<usize> {
    tx_state_in(0, hz)
}

/// CWX paddle bit held longer than this unkeys (B10.5a): not before 1000 ms.
pub const CWX_CAP_MS: u64 = 1000;

/// The keyer's inputs at a tick or paddle edge ([`Keyer::cw_sync`]).
#[derive(Clone, Copy, Debug)]
pub struct CwInputs<'a> {
    /// The key in force: the key path's source, set only past the key sequence's RF step.
    pub active: bool,
    pub dot: bool,
    pub dash: bool,
    pub duc: &'a DucSettings,
    /// Counts the changes of `duc` (the keyer timer compares it instead of the settings).
    pub duc_generation: u32,
    pub now_us: u64,
}

/// The radio side of a key. Only a [`KeyPermit`] can call [`Keyer::key`]. `key` returns true
/// if the PA is now actually keyed (`TX_STATE` bit 0 means "PA actually keyed", Table B8-2).
/// `cw_element` switches the keyer's CW waveform on or off inside a keyed transmission; it is
/// called only between a successful `key` and the next `unkey`.
pub trait Keyer: RfActuator {
    fn key(&mut self, permit: &KeyPermit<'_>) -> bool;
    fn cw_element(&mut self, on: bool);
    /// The keyer at the key path's tick and paddle edges (KeyPath::run_keyer): whether the key is
    /// in force (`active`: the key path's source, set only past the key sequence's RF step), the
    /// paddles as the keyer takes them, the DUC settings in force, and the time. `cw` is the key
    /// path's keyer: on return, as the keyer stands now. The default steps it here, at the tick
    /// (host tests, and every board without a keyer timer). The board gives the inputs to its
    /// keyer timer (crate::cw_timer, on the safety executor, which steps the one keyer at the
    /// actual microsecond of each edge) and copies that keyer back into `cw` as the key path's
    /// mirror (spec's reading of 21 Dec, item (2); gate's terms).
    fn cw_sync(&mut self, cw: &mut CwKeyer, i: &CwInputs<'_>) {
        if i.active {
            cw.step_us(i.now_us, i.dot, i.dash, i.duc);
        }
    }
    /// One step of a running ATU tune cycle (A3.9b; HIS-08): `None` still tuning, `Some(true)`
    /// tuned, `Some(false)` failed. Called only while a cycle holds the key.
    fn atu_step(&mut self, now_ms: u64) -> Option<bool>;
    /// The tuned state a cycle that ended tuned leaves (0103 (a); its form, the latch words, is
    /// HIS-08 / P-ATU-1). Read once, right after [`Keyer::atu_step`] gave `Some(true)`.
    fn atu_result(&mut self) -> u32 {
        0
    }
    /// At every key but a tune cycle's: set the ATU to the state stored for the band and antenna
    /// in use, or bypass it (`None`) where none is stored (A3.9b item 7; 0103 point 1).
    fn atu_recall(&mut self, _state: Option<u32>) {}
    /// The drive in force, on the P2 drive scale 0-255 (0085, 0086): once just before every key
    /// (`key`), and at every pass while keyed. The board makes DAC channel 1's code of it ([HIS]
    /// HIS 85) through `keyseq::DriveWriter`, which writes nothing before its key sequence reaches
    /// RF, and 0 first at the unkey (M4 S2-3).
    fn drive_level(&mut self, _level: u8) {}
    /// The relays of the RF path were commanded to `state` (A3.9a items 1-3, the relays' own
    /// command time): given on the same call that commands them, so the hardware moves when the
    /// settle clock starts. The board writes the state's relays (chain A's TX low-pass bit for a
    /// TX state, `keyseq::chain_a_frame`; M4 S2-5); never bit 7 or PA10, which are the key
    /// sequence's.
    fn relay_state(&mut self, _state: crate::relays::PathState) {}
    /// P-RF-2 and P-RF-3 as the relays hold them, or `None` without relays: once just before
    /// every key, after the permit, beside [`Keyer::drive_level`]. The board's key sequence judges
    /// B10.5's key latency with it (`keyseq::run_key`; without it, FactsPending) (M4 S2-4).
    fn key_timing(&mut self, _timing: Option<crate::relays::Timing>) {}
    /// Every pass (`KeyPath::tick`), with the time and the forward power of the last sample: the
    /// board carries on an unkey that waits for RF to be gone (`keyseq::UnkeyRun`; fw-m2's F3).
    fn unkey_poll(&mut self, _now_ms: u64, _fwd_mw: Option<u32>) {}
    /// A key sequence is under way (fw's F2 on 70b03154; `keyseq::KeyRun`): [`Keyer::key`]
    /// answered false because its settle runs over passes. The key path keeps the edge as a
    /// pending key and calls `key` again with a new permit at each pass (`KeyPath::poll_relays`),
    /// or `unkey` when it gives the key up. Default: never.
    fn key_pending(&self) -> bool {
        false
    }
    /// The board's unkey sequence waits for RF gone and has not yet released SEND
    /// (`keyseq::UnkeyRun::pending`). While it does, the relays command nothing (A3.9a items 1 and
    /// 4; T-A3-76). Default: never (host tests and boards without an unkey run).
    fn unkey_pending(&self) -> bool {
        false
    }
    /// The board's key sequence has its own settle step (keyseq KeyRun: t_settle, or the bias
    /// settle if longer, after its T/R relay's command), so a key through the relays need not
    /// wait their settle first: one settle from the last relay command (A3.9a items 2, 3a).
    /// Default: no (host tests whose key is at once).
    fn key_settles(&self) -> bool {
        false
    }
}

/// Antenna connectors whose tuned ATU states are kept (record `antennas` [7:0] = 2; 0103).
pub const ATU_ANTENNAS: usize = 2;

/// The TX request bits of one High Priority packet from the owner ([P2] bytes 4, 5; B10.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    /// Byte 4 bit [1].
    pub ptt: bool,
    /// Byte 5 bit [0]: host CW selected.
    pub cwx: bool,
    /// Byte 5 bits [1], [2]: the paddles; ignored while bit [0] is clear (B10.5a).
    pub dot: bool,
    pub dash: bool,
    /// Bytes 329-332: DUC0 frequency, phase word (B3.8; Table A3-2); `None` if not carried.
    pub duc0: Option<u32>,
    /// Bytes 0-3: the packet's number ([P2] sequence number; B11.6a); 0 when unnumbered.
    pub seq: u32,
    /// Byte 345: the DUC0 drive level, 0-255 (B10.8; Table B7-2); `None` if not carried.
    pub drive: Option<u8>,
}

impl Requests {
    pub fn parse(p: &[u8]) -> Self {
        let (b4, b5) = (p.get(4).copied().unwrap_or(0), p.get(5).copied().unwrap_or(0));
        let cwx = b5 & 0x01 != 0;
        let duc0 = p.get(329..333).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let seq = p.get(0..4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let drive = p.get(345).copied();
        Requests { ptt: b4 & 0x02 != 0, cwx, dot: cwx && b5 & 0x02 != 0, dash: cwx && b5 & 0x04 != 0, duc0, seq, drive }
    }
    /// The CWX TX request: bit [0] and at least one paddle (B10.5a).
    pub fn cwx_request(&self) -> bool {
        self.cwx && (self.dot || self.dash)
    }
}

#[derive(Debug)]
pub struct KeyPath {
    /// The RF-path relays in time (A3.1b, A3.9a items 1-3a; `relays`), once P-RF-1, P-RF-2 and
    /// P-RF-3 are known (M4 step 3). `None` in this build: an edge then keys or is refused at
    /// once, and `KeyContext::rf_path_ready` is the caller's.
    relays: Option<crate::relays::Relays>,
    /// The relays' state last given to the keyer (`Keyer::relay_state`; M4 S2-5).
    relay_out: Option<crate::relays::PathState>,
    /// The source whose edge waits for the relays (A3.9a item 3).
    relay_wait: Option<Source>,
    /// A key whose sequence is under way on the board ([`Keyer::key_pending`]; fw's F2): its
    /// source, until the board reports the PA keyed, the key is given up, or it fails. `TX_STATE`
    /// bit 0 stays 0 meanwhile; the core holds the transmission (`TxCore::tx_request`).
    key_wait: Option<Source>,
    /// The receive state of the DDC0 frequency in force (P-RF-1's filter plan,
    /// the caller's mapping; [`KeyPath::rx_state_changed`]): where the relays return after each
    /// unkey (A3.9a item 4), and the state a receive change commands while unkeyed (A3.1b).
    rx_state: Option<crate::relays::PathState>,
    /// The forward power of the last sample, for RF gone by threshold (P-RF-3).
    last_fwd_mw: Option<u32>,
    prev: Requests,
    req: Requests,
    /// The DUC0 frequency in force, Hz (A3.9; `None` before the owner's first one).
    tx_hz: Option<u64>,
    /// The configured region (A1.6 C-6): whose transmit ranges apply.
    region: u8,
    /// Bit *i*: `tx_band` entry *i* has a forward-power limit in force of 0 W and is closed, not
    /// a transmit range in force (0084 (a)). Every band closed until the board sets it from the
    /// configuration (fail-closed; fw re-review N4).
    closed: u16,
    source: Option<Source>,
    /// The key of A3.1a: the edge accepted, the first step of the key sequence (A3.9a item 4),
    /// not the later moment RF is enabled. The maximum continuous TX time counts from it (0022
    /// §88 item 2; T-B10-40; emu ek35 on 7b918c61: counted from the end of the key sequence).
    keyed_at: u64,
    /// While the board's key sequence runs over passes (`key_wait`): when it started.
    key_wait_since: u64,
    last_hp_ms: u64,
    dot_since: Option<u64>,
    dash_since: Option<u64>,
    /// After a refused, stopped or capped CWX request: keying needs both paddles at 0 first.
    cwx_blocked: bool,
    /// The paddles of the CWX press that started A3.9a item 4's key sequence (iambic only; emu's
    /// T-B10-51 on f0d1c1f5; B10.5a item 4, spec 6775dca2): the first element is sent whole once
    /// key-on has started that sequence, so a release before the key is answered does not give it
    /// up, and the keyer takes this press as its first element once the key is in force. Item
    /// 3's wait (the relays' t_settle) latches nothing.
    first_press: Option<(bool, bool)>,
    /// The last edge's relays had to move and the board's key sequence settles them (`Keyer::
    /// key_settles`): its settle step is then A3.9a item 3's wait for that edge, so a CWX press is
    /// latched only once the settle has ended with it still held (emu's T-B10-51 (2) on 0cec9687,
    /// B1 lane c: a dot released 5 ms into it gave a whole element; spec's T-B10-51).
    settle_is_wait: bool,
    /// A key under way failed on the board with its request still held (a drive write that failed
    /// at the key, A3.5; T-A3-79), given up at this pass. Its fault entry drops the arm at the
    /// board's next fault check (P2::sync_faults), which then clears this ([`Self::faults_synced`]):
    /// that drop reports it with unkey reason 5, as for a transmission the drop ends. Not cleared
    /// by the tick: the safety tick runs from any check once due, so several ticks can come
    /// before the next pass's fault check (emu's T-A3-79 at-key run on 660a2a4e: no TX_STATE push).
    key_failed: bool,
    /// Break-in clear: the CWX request has been 0 since the PTT key (B10.5b item 2.2).
    cwx_ready: bool,
    last_unkey: u8,
    limit_id: u8,
    pa_disabled: bool,
    outside: bool,
    /// DUC-specific settings in force, and the latest one received while keyed (B10.5b item 3).
    duc: DucSettings,
    /// Counts the changes of `duc` (the keyer timer compares it instead of the settings).
    duc_generation: u32,
    pending: Option<DucSettings>,
    cw: CwKeyer,
    element_on: bool,
    /// `ATU_STATE` once the ATU parameters are set (0 bypass, 2 tuning, 3 tuned, 4 failed).
    atu_state: u8,
    /// `ATU_MODE` (0100): 0 bypass, 1 in line. An RX-side setting, kept over a session end.
    atu_mode: u8,
    /// Tuned ATU states in RAM, one per (`tx_band` entry, antenna) (0103 (a)): lost at a reset,
    /// kept over a session end. Nothing goes to flash (0055).
    atu_states: [[Option<u32>; ATU_ANTENNAS]; TX_RANGES.len()],
    /// The antenna in use (1 to [`ATU_ANTENNAS`]; 0 unknown, until P-ANT-1: counted as 1).
    antenna: u8,
    /// The state of the running cycle, once it reported tuned.
    atu_word: Option<u32>,
    /// The running cycle ended tuned (set just before its unkey).
    atu_tuned: bool,
    atu_since: u64,
    atu_last_end: Option<u64>,
    /// The time of the last call, for the end of an ATU cycle.
    now_ms: u64,
    /// `LIMIT_STATUS` [31:16]: limits tripped (`UNKEY` or stronger) since the last TX request.
    tripped: u16,
    /// `TRIP_COUNT`: limit trips with `UNKEY` or stronger since power-on, saturating.
    pub trips: u32,
    /// Stale High Priority packets (B11.6a): the order filter and its counters.
    pub order: crate::hp_order::HpOrder,
    /// P-PWR-1 (drive to power) for the band; `None` while pending (0085). With
    /// [`KeyPath::set_drive_maps`] given, the band's map of the stored set, chosen at each key.
    pub drive_map: Option<crate::drive::DriveMap>,
    /// P-PWR-1 of the stored set per `tx_band` entry (radio calset::drive_maps_of_set), `None`
    /// before the board gives them (host tests set `drive_map` alone then). A band without a map
    /// keys with a drive cap of 0 (fail closed; since 0136 (a) a falling P-PWR-1 is refused at the
    /// write and not held at start, so this stays only as the defence, 0136 item 4). Under a
    /// measurement build's flag, a band without a map keys at the flag's drive cap instead (at
    /// most 25, 0105 item 4, as before P-PWR-1), not 0: unreachable through a held set, as
    /// DriveMap::new refuses nothing p4::p_pwr_1 accepts (fw-m2's M1 on fe0f7455).
    drive_maps: Option<[Option<crate::drive::DriveMap>; TX_RANGES.len()]>,
    /// The power limit of each transmit range, mW: the lower of the band's built-in maximum and
    /// its C-3 limit (radio record::band_limits_mw; fw review M1). Until the board sets it, no
    /// band limit (the context's limit alone; host tests).
    band_limit_mw: [u32; TX_RANGES.len()],
    /// The host's drive level (High Priority byte 345; B10.8) and the cap set at the key (0085).
    host_drive: u8,
    drive_cap: u8,
    /// *L* and the TX mode class at the key (the same as the drive cap's), for the forward-power
    /// row's samples while keyed (A3.4c, Table A3-3; [`KeyPath::on_sample`]).
    key_limit_mw: u32,
    key_class: Option<crate::limits::ModeClass>,
    /// The ATU profile's tune drive (A3.9b item 3; P-ATU-1 pending: 0).
    pub tune_drive: u8,
    /// `REDUCE` on the drive path (0086 point 4, spec/draft e690e00; fw review F1): the fixed
    /// forward-power cap of the SWR and PA temperature rows, as the latest sample gives it, mW.
    reduce_cap_mw: Option<u32>,
    /// The drive lowered by the closed loop of the forward-power and supply rows: a step per
    /// sample while a row asks for it. It holds over a change of source within one
    /// transmission; the supply's lifts once the row stops asking, the forward power's at the
    /// next TX request (Table A3-2).
    reduce_lowered: Option<u8>,
    reduce_by_fwd: bool,
    /// The operator's measurement flag in force (0105; a measurement build only, never set in a
    /// release): its power cap, mW PEP, and its drive cap.
    measurement: Option<(u32, u8)>,
    /// The rows of Table A3-2 from the stored set and the build (radio
    /// calset::calibrated_rows_of_set): `PENDING` until the board gives them. The limits in force
    /// are these, with the measurement flag's provisional rows only where these are pending
    /// ([`KeyPath::set_measurement`]).
    cal_rows: crate::limits::Thresholds,
    /// S2 (1000 × SWR) and T3 (m°C) in force from `LIMIT_SWR`, `LIMIT_PA_TEMP` and C-3 tags 9 and 10
    /// (radio regmap s2_in_force, t3_in_force; T-A3-03): each tightens its row ([`KeyPath::set_limit_overrides`]).
    limit_overrides: (Option<u32>, Option<u32>),
    /// The sensor limits of Table A3-2 (limits.rs); radio state, kept over a session end.
    pub limits: crate::limits::Limits,
    /// Hang delays above 2000 ms and keyer speeds above 60 wpm clamped (Table B10-1, B10.5a
    /// item 1; `GET_STATS`).
    pub cw_hang_clamped: u64,
    pub cw_speed_clamped: u64,
    /// The latest clamped values received, for the log entry of A1.7 (`CW hang delay <ms>
    /// clamped to 2000`, `CW speed <S> used as 60`; Table B10-1, B10.5a item 1).
    pub cw_hang_last: u16,
    pub cw_speed_last: u8,
}

impl Default for KeyPath {
    fn default() -> Self {
        KeyPath::new()
    }
}

impl KeyPath {
    pub fn new() -> Self {
        KeyPath {
            relays: None,
            relay_out: None,
            relay_wait: None,
            key_wait: None,
            rx_state: None,
            last_fwd_mw: None,
            prev: Requests::default(),
            req: Requests::default(),
            tx_hz: None,
            region: 0,
            closed: u16::MAX,
            source: None,
            keyed_at: 0,
            key_wait_since: 0,
            last_hp_ms: 0,
            dot_since: None,
            dash_since: None,
            cwx_blocked: false,
            first_press: None,
            settle_is_wait: false,
            key_failed: false,
            cwx_ready: false,
            last_unkey: 0,
            limit_id: 0,
            pa_disabled: true,
            outside: false,
            duc: DucSettings::SESSION_START,
            duc_generation: 1,
            pending: None,
            cw: CwKeyer::default(),
            element_on: false,
            cw_hang_clamped: 0,
            cw_speed_clamped: 0,
            cw_hang_last: 0,
            cw_speed_last: 0,
            atu_state: ATU_BYPASS,
            atu_mode: 0,
            atu_states: [[None; ATU_ANTENNAS]; TX_RANGES.len()],
            antenna: 0,
            atu_word: None,
            atu_tuned: false,
            atu_since: 0,
            atu_last_end: None,
            now_ms: 0,
            tripped: 0,
            trips: 0,
            order: crate::hp_order::HpOrder::new(),
            drive_map: None,
            drive_maps: None,
            band_limit_mw: [u32::MAX; TX_RANGES.len()],
            host_drive: 0,
            drive_cap: 0,
            key_limit_mw: 0,
            key_class: None,
            tune_drive: 0,
            reduce_cap_mw: None,
            reduce_lowered: None,
            reduce_by_fwd: false,
            measurement: None,
            cal_rows: crate::limits::Thresholds::PENDING,
            limit_overrides: (None, None),
            limits: crate::limits::Limits::new(crate::limits::Thresholds::PENDING),
        }
    }

    /// The drive the radio commands: one drive path for every TX source (0086 (a)), capped at the
    /// key (0085 (a)). PTT with DUC I&Q, CWX and KEY all transmit at the host's drive level (High
    /// Priority byte 345, B10.8) through the mapping of P-PWR-1; the ATU tune cycle alone uses the
    /// tune power (A3.9b item 3). Either is capped at the drive that P-PWR-1 maps to *L* for the
    /// band, set at each key before RF. `REDUCE` lowers that same path (0086 point 4): the drive in
    /// force is the lowest of that, the drive P-PWR-1 maps to the SWR or PA temperature cap, and
    /// the drive lowered by the forward-power or supply loop; the host's byte 345 itself is never
    /// changed (0007 rule 4). 0 while unkeyed. Whether the board applies it by DAC channel 1, by
    /// scaling the DUC samples, or both, is its choice within P-PWR-1.
    pub fn drive_in_force(&self) -> u8 {
        self.drive_of(self.source)
    }

    /// [`KeyPath::drive_in_force`] for the source `src`: at a key, the source about to key.
    fn drive_of(&self, src: Option<Source>) -> u8 {
        let d = match src {
            None => return 0,
            Some(Source::Atu) => self.tune_drive,
            Some(Source::Ptt) | Some(Source::Cwx) | Some(Source::Key) => self.host_drive,
        };
        let d = d.min(self.drive_cap);
        // 0105: under the measurement flag and before P-PWR-1, the flag's drive cap too (the
        // lowest of byte 345, REDUCE's drive and the drive cap; with a map the power cap acts
        // through it as a C-3 limit instead).
        let d = match (self.measurement, &self.drive_map) {
            (Some((_, cap)), None) => d.min(cap),
            _ => d,
        };
        let d = self.reduce_cap_mw.map_or(d, |mw| d.min(self.drive_for_cap(mw)));
        self.reduce_lowered.map_or(d, |l| d.min(l))
    }

    /// The highest drive whose power stays at or below `mw` (P-PWR-1, the band's drive map; 0085).
    /// Without a map no drive is known to stay below a cap: 0 (fail closed).
    fn drive_for_cap(&self, mw: u32) -> u8 {
        self.drive_map.as_ref().map_or(0, |m| m.max_drive_for(mw))
    }

    /// Fold one sample's `REDUCE` into the drive path (0086 point 4; fw review F1).
    fn fold_reduce(&mut self, cap_mw: Option<u32>, lower_drive: u16) {
        self.reduce_cap_mw = cap_mw;
        if self.source.is_none() {
            return;
        }
        if lower_drive != 0 {
            // A step of an eighth of the drive in force, at least 1, per sample while asked.
            let d = self.drive_in_force();
            self.reduce_lowered = Some(d - (d / 8).max(1).min(d));
            self.reduce_by_fwd |= lower_drive & (1 << crate::limits::id::FWD_POWER) != 0;
        } else if !self.reduce_by_fwd {
            self.reduce_lowered = None;
        }
    }

    /// The TX path may be open (A3.6b; 0088 (a)): only while a transmission is keyed in the
    /// sense of A3.4d, the CW hang delay included (the source stays set until the unkey at its
    /// end). The arm opens nothing: armed and unkeyed, the TX path check runs as when unarmed.
    pub fn tx_path_open(&self) -> bool {
        self.source.is_some()
    }

    /// When the key path last acted on a High Priority packet, ms (B10.5's keyed timeout runs from
    /// it): the board's stamp for A3.6 "Stall while keyed" (0147 (b)).
    pub fn last_hp_ms(&self) -> u64 {
        self.last_hp_ms
    }

    pub fn keyed(&self) -> Option<Source> {
        self.source
    }

    /// Keyed, or a key under way: the relays settling for it (A3.9a item 3) or the board's key
    /// sequence running over passes (A3.9a item 4). "While transmitting" of B9.4's status rate
    /// counts from the key, so its first packet comes within 2 ms of it (0139 point 3; emu ek26
    /// on 7b0495ca: none for 16.7 ms of the key sequence).
    /// The request the radio is keyed by for the order filter's release rule (B11.6a): a key
    /// waiting for the relays (A3.9a item 3) or under way on the board counts as keyed, for a run
    /// packet and a stop alike (fw-m4 on 73a8d45a: a stale stop during the settle released nothing).
    #[inline(never)]
    fn keyed_by(&self) -> Option<crate::hp_order::KeyedBy> {
        match self.source.or(self.relay_wait).or(self.key_wait) {
            Some(Source::Ptt) => Some(crate::hp_order::KeyedBy::Ptt),
            Some(Source::Cwx) => Some(crate::hp_order::KeyedBy::Cwx),
            _ => None,
        }
    }

    /// Keyed: the key of A3.1a, ms, where B10.5's underflow starts (spec 70abc7dd): the key
    /// sequence's first step (`keyed_at`), or with an RF-path change the end of the one settle,
    /// the pass that keyed (`now`, the caller's). Not the RF enable (emu's T-B10-32 on 73a8d45a:
    /// counted from the RF step, the unkey came 75 ms after RF enable, about 96 ms after the key).
    pub fn underflow_from(&self, now: u64) -> u64 {
        if self.settle_is_wait { now } else { self.keyed_at }
    }

    #[inline(never)]
    pub fn keyed_or_keying(&self) -> bool {
        self.source.or(self.relay_wait).or(self.key_wait).is_some()
    }

    pub fn duc(&self) -> &DucSettings {
        &self.duc
    }

    /// The `tx_band` entry that holds the DUC0 frequency in force (region independent:
    /// [`tx_state_of`]); `None` outside every entry. The sensor laws convert with its constant set
    /// (0095 point 6; calset::sensor_cal_for).
    pub fn tx_band(&self) -> Option<usize> {
        self.tx_hz.and_then(tx_state_of)
    }

    /// The DUC0 frequency in force lies inside a transmit range (A3.1a; Table A3-2).
    pub fn tx_in_range(&self) -> bool {
        self.tx_hz.and_then(|h| self.state_of(h)).is_some()
    }

    /// The RF-path state of a TX frequency in the configured region.
    pub fn state_of(&self, hz: u64) -> Option<usize> {
        // A band at 0 W is not a transmit range in force (0084 (a)): outside, as any frequency
        // outside the ranges (no key, not latched, TX_STATE bit 3; a retune into it unkeys with
        // LIMIT_TX_FREQ; ATU_TUNE NOT_KEYABLE).
        tx_state_in(self.region, hz).filter(|&i| self.closed & (1 << i) == 0)
    }

    /// The bands closed at 0 W (0084 (a)), bit *i* for `tx_band` entry *i*; set with the region,
    /// from the limits in force (built-in and C-3, which do not change while armed).
    pub fn set_closed_bands(&mut self, mask: u16) {
        self.closed = mask;
    }

    /// The power limit of each transmit range (record::band_limits_mw: built-in band maximum
    /// and C-3); set with the region, kept over a session end (it is the configuration's).
    /// The operator's measurement flag (0105): `Some((power cap mW, drive cap))` when set, `None`
    /// when cleared. While set, the provisional limits of a measurement build are in force
    /// (limits::Thresholds::provisional); cleared, every row waits for its values again. Only a
    /// measurement build calls this (board feature `measurement`).
    #[cfg(feature = "measurement")]
    pub fn set_measurement(&mut self, flag: Option<(u32, u8)>) {
        self.measurement = flag;
        // The rows from the set and the build (P-SEN-1, P-SEN-3, P-PWR-2, P-PWR-3) are kept as
        // they are; the flag's provisional rows fill only those still pending.
        self.apply_rows();
    }

    /// The rows of Table A3-2 from the stored set and the build, at start and after every
    /// calibration write (board p2.rs calibration_changed; radio calset::calibrated_rows_of_set).
    pub fn set_calibrated_rows(&mut self, rows: crate::limits::Thresholds) {
        self.cal_rows = rows;
        self.apply_rows();
    }

    /// S2 and T3 in force from the registers and C-3 (Table B8-2 `LIMIT_SWR`: "replaces S2 when
    /// stricter, S1 in force becomes the lower of S1 and this value"; `LIMIT_PA_TEMP`: "replaces
    /// T3 when stricter"), given by the board every pass; applied only on a change.
    pub fn set_limit_overrides(&mut self, s2_x1000: Option<u32>, t3_mc: Option<u32>) {
        if self.limit_overrides != (s2_x1000, t3_mc) {
            self.limit_overrides = (s2_x1000, t3_mc);
            self.apply_rows();
        }
    }

    /// The limits in force: each row from the set and the build where given, else the
    /// measurement flag's provisional row while the flag is set (0105 point 5), else pending.
    fn apply_rows(&mut self) {
        use crate::limits::Thresholds;
        // Only a measurement build has the flag and its provisional rows.
        #[cfg(feature = "measurement")]
        let base = if self.measurement.is_some() { Thresholds::provisional() } else { Thresholds::PENDING };
        #[cfg(not(feature = "measurement"))]
        let base = Thresholds::PENDING;
        let c = self.cal_rows;
        let (s2, t3) = self.limit_overrides;
        // The registers' S2 and T3 tighten the rows (never loosen them).
        let swr = c.swr.or(base.swr).map(|mut w| {
            if let Some(v) = s2 {
                w.s2_x1000 = w.s2_x1000.min(v);
                w.s1_x1000 = w.s1_x1000.min(w.s2_x1000);
            }
            w
        });
        let pa_temp = c.pa_temp.or(base.pa_temp).map(|mut p| {
            if let Some(v) = t3 {
                p.t_mc[2] = p.t_mc[2].min(v.min(i32::MAX as u32) as i32);
                // 0138 (a): a T3 at or below T2 or T1 lowers them in force (T2 the lower of T2 and
                // T3, T1 the lower of T1 and that T2), so WARN and REDUCE come no later than the
                // unkey; T4 unchanged; nothing stored, they follow the T3 in force.
                p.t_mc[1] = p.t_mc[1].min(p.t_mc[2]);
                p.t_mc[0] = p.t_mc[0].min(p.t_mc[1]);
            }
            p
        });
        self.limits.set_thresholds(Thresholds {
            swr,
            pa_temp,
            fwd: c.fwd.or(base.fwd),
            supply: c.supply.or(base.supply),
            current_ma: c.current_ma.or(base.current_ma),
            sensors: c.sensors.or(base.sensors),
            rf_not_keyed: c.rf_not_keyed.or(base.rf_not_keyed),
            pa_temp_tau_ms: c.pa_temp_tau_ms.or(base.pa_temp_tau_ms),
        });
    }

    /// The measurement flag in force (0105).
    pub fn measurement(&self) -> Option<(u32, u8)> {
        self.measurement
    }

    pub fn set_band_limits(&mut self, mw: [u32; TX_RANGES.len()]) {
        self.band_limit_mw = mw;
    }

    /// P-PWR-1 of the stored set in force, one map per `tx_band` entry, or `None` without one
    /// (the board, at start and after every calibration write: p2.rs calibration_changed). The
    /// map of the band in force becomes `drive_map` at once and again at each key (0085: the cap
    /// at every key, for the band in use). Calibration writes come only outside a session
    /// (status 57) and unarmed (50), so no key is under way here.
    pub fn set_drive_maps(&mut self, maps: Option<[Option<crate::drive::DriveMap>; TX_RANGES.len()]>) {
        self.drive_maps = maps;
        self.drive_map = self.band_drive_map();
    }

    /// The stored set's map for the band of the DUC0 frequency in force (none without maps, a
    /// band or a map for it).
    fn band_drive_map(&self) -> Option<crate::drive::DriveMap> {
        let maps = self.drive_maps.as_ref()?;
        maps[self.tx_hz.and_then(|h| self.state_of(h))?]
    }

    /// The power limit of `tx_band` entry `band` the key path holds, mW (`set_band_limits`; u32::MAX
    /// for no such band, as before the board sets them).
    pub fn band_limit_mw(&self, band: usize) -> u32 {
        self.band_limit_mw.get(band).copied().unwrap_or(u32::MAX)
    }

    /// The configured region (A1.6 C-6). Management refuses a change while a session runs, and
    /// so while armed or keyed (A1.6 C-6; status 57); set at start and after a configuration
    /// change. A change under a key would unkey with `LIMIT_TX_FREQ` at the next frequency.
    /// The relays of the RF path, once P-RF-1, P-RF-2 and P-RF-3 are known (M4 step 3).
    pub fn set_relays(&mut self, r: Option<crate::relays::Relays>) {
        self.relays = r;
        self.relay_out = None;
        self.relay_wait = None;
    }

    /// Give the keyer the relays' state when it changed (`Keyer::relay_state`; M4 S2-5). Called at
    /// the end of every entry that can command the relays and has the keyer, in the same call.
    /// The relays held while the board's unkey sequence still holds SEND (T-A3-76).
    fn hold_relays(&mut self, rf: &impl Keyer) {
        let (held, settles) = (rf.unkey_pending(), rf.key_settles());
        if let Some(r) = self.relays.as_mut() {
            r.hold(held);
            r.settle_in_key(settles);
        }
    }

    fn sync_relays(&mut self, rf: &mut impl Keyer) {
        // No relay frame while the board's unkey still waits for RF gone (A3.9a items 1 and 4,
        // HIS 85: no T/R or relay write under RF): what changed goes at the first entry after
        // the unkey's T/R step. emu's unkey 399 of T-A3-81 on f3857a77: a session end during the
        // wait re-sent the relays' TX frame (bit 7 clear, 0x90 to 0x10) 10.6 ms after RF off.
        if rf.unkey_pending() {
            return;
        }
        let Some(s) = self.relays.as_ref().map(|r| r.state()) else { return };
        if self.relay_out != Some(s) {
            self.relay_out = Some(s);
            rf.relay_state(s);
        }
    }

    /// The source whose edge waits for the relays, if any (A3.9a item 3).
    pub fn relay_wait(&self) -> Option<Source> {
        self.relay_wait
    }

    /// A key at an edge, through the relays when they are known: the TX state of the DUC0
    /// frequency in force, switched and settled, keys now; else the edge waits ([`Self::poll_relays`])
    /// or is refused (A3.1b "at every key", A3.9a items 2 and 3). Without relays, or for a
    /// frequency outside every range (refused by the key rule itself), the key is tried at once.
    fn key_or_wait(&mut self, s: Source, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let need = self.tx_hz.and_then(|h| self.state_of(h));
        let fwd = self.last_fwd_mw;
        self.hold_relays(rf);
        self.settle_is_wait = false;
        let (Some(r), Some(b)) = (self.relays.as_mut(), need) else { return self.try_key(s, now, tx, ctx, rf) };
        let need = crate::relays::PathState::Tx(b);
        let moves = rf.key_settles() && !r.in_place(need, now * 1000);
        let out = r.edge(s, need, now * 1000, fwd);
        self.settle_is_wait = moves;
        match out {
            crate::relays::Outcome::Key => {
                // The relays' new state on chain A before the key reads it (a key that need not
                // wait their settle comes in the pass that commanded them).
                self.sync_relays(rf);
                self.key_through_relays(s, now, tx, ctx, rf)
            }
            crate::relays::Outcome::Wait => {
                self.relay_wait = Some(s);
                false
            }
            crate::relays::Outcome::Refused(_) => false,
        }
    }

    /// The relays are in place and settled: try the key with the RF path ready, and tell the
    /// relays if the core refuses it.
    fn key_through_relays(&mut self, s: Source, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let keyed = self.try_key(s, now, tx, &KeyContext { rf_path_ready: true, ..*ctx }, rf);
        // An iambic CWX press held through the relays' t_settle starts the key sequence of A3.9a
        // item 4 here: from that start the press is the first element, sent whole whatever the
        // paddles do next (B10.5a item 4, spec 6775dca2), as a press that arrives during the
        // sequence is (on_high_priority). Before, only that later press was latched, so a dot held
        // through the settle and released inside the sequence formed no element (emu's T-B10-51
        // break-in case on 6185106c: DDC0 and DUC0 in different bands, a 30 ms dot; the key sequence
        // started 20.73 ms after the press, the release came 9.2 ms later inside it, and the key
        // was given up: key-on to key-off 10.6 ms, no element).
        // Both callers come here with the request held (poll_relays_inner's `still`, key_or_wait's
        // edge), and a key wait of Cwx is this source's.
        if !keyed {
            self.latch_first_press(self.key_wait, false);
        }
        // A key under way on the board is not refused (fw's F2): the relays hear of it when it
        // is given up (Self::give_up_key).
        if !keyed
            && self.key_wait.is_none()
            && let Some(r) = self.relays.as_mut()
        {
            r.not_keyed();
        }
        keyed
    }

    /// Time passes for the relays (call every pass with the A3.1a context of now): pending relay
    /// commands go out, RF gone is judged, and a waiting edge keys once the relays have settled
    /// if its request is still asserted and the key rule holds at that moment, or is refused at
    /// the bound, not latched (A3.9a item 3). Returns true if `TX_STATE` changed.
    /// The receive frequency in force changed to the receive state `rx` (DDC0; the caller maps it
    /// by P-RF-1's filter plan, A3.1b): commanded once RF is gone while unkeyed; deferred while
    /// keyed or while an edge waits for the relays, and applied at the next unkey (A3.9a items 3,
    /// 3a, 4; T-A3-52, -54). Never an RF-path change of the TX side: it neither refuses a waiting
    /// edge nor ends a hang delay.
    pub fn rx_state_changed(&mut self, rx: crate::relays::PathState, now: u64, rf: &mut impl Keyer) {
        self.hold_relays(rf);
        self.rx_state = Some(rx);
        let fwd = self.last_fwd_mw;
        if let Some(r) = self.relays.as_mut() {
            r.rx_changed(rx, now * 1000, fwd);
        }
        self.sync_relays(rf);
    }

    /// The relays at an unkey or a drop (A3.9a items 1, 4): no relay moves until RF is gone,
    /// then back to the receive state in force, if known.
    fn relays_unkey(&mut self) {
        let (now, fwd, rx) = (self.now_ms * 1000, self.last_fwd_mw, self.rx_state);
        if let Some(r) = self.relays.as_mut() {
            r.unkey(now);
            if let Some(rx) = rx {
                r.rx_changed(rx, now, fwd);
            }
        }
    }

    pub fn poll_relays(&mut self, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        self.hold_relays(rf);
        let pending = self.poll_key_wait(now, tx, ctx, rf);
        let out = self.poll_relays_inner(now, tx, ctx, rf) || pending;
        self.sync_relays(rf);
        out
    }

    fn poll_relays_inner(&mut self, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let fwd = self.last_fwd_mw;
        let Some(r) = self.relays.as_mut() else { return false };
        let out = r.poll(now * 1000, fwd);
        r.back_to_rx(now * 1000, fwd);
        // The relays' state on chain A before a key reads it (as in key_or_wait).
        self.sync_relays(rf);
        let Some(s) = self.relay_wait else { return false };
        let before = self.tx_state();
        match out {
            Some(crate::relays::Outcome::Key) => {
                self.relay_wait = None;
                // A3.9a item 3's wait (the relays' t_settle): a paddle released meanwhile forms no
                // element (B10.5a item 4, spec 6775dca2); nothing is latched here. The tune cycle
                // runs until aborted, which ends the wait (A3.9b item 2).
                let still = self.still(s, false);
                if !still {
                    if let Some(r) = self.relays.as_mut() {
                        r.not_keyed();
                    }
                } else if self.key_through_relays(s, now, tx, ctx, rf) {
                    if s == Source::Ptt {
                        self.cwx_ready = !self.req.cwx_request();
                    }
                } else if s == Source::Atu {
                    self.atu_wait_ended(now);
                }
            }
            Some(crate::relays::Outcome::Refused(_)) => {
                self.relay_wait = None;
                if s == Source::Cwx {
                    self.cwx_blocked = true;
                    self.first_press = None;
                }
                if s == Source::Atu {
                    self.atu_wait_ended(now);
                }
            }
            _ => {}
        }
        self.tx_state() != before
    }

    /// The request of a waiting edge (`latched`: or a key under way, whose latched first element
    /// keeps it, T-B10-51) is still asserted. One body for its two callers.
    #[inline(never)]
    fn still(&self, s: Source, latched: bool) -> bool {
        match s {
            Source::Ptt => self.req.ptt,
            Source::Cwx => self.req.cwx_request() || (latched && self.first_press.is_some()),
            Source::Atu => true,
            Source::Key => false,
        }
    }

    /// A waiting edge refused by a change during the wait (A3.9a item 3: not latched); a refused
    /// CWX edge blocks the keyer until its request is released, as at the bound.
    fn refuse_relay_wait(&mut self) {
        if self.relay_wait == Some(Source::Cwx) {
            self.cwx_blocked = true;
        }
        self.cancel_relay_wait();
    }

    /// A waiting edge ends without a key (not latched); a waiting tune cycle ends failed.
    /// A key under way on the board, at a pass (fw's F2): it goes on while its request is still
    /// asserted and the key rule holds now (a new permit, `TxCore::tx_request`), as a waiting edge
    /// does (A3.9a item 3); else it is given up. Returns true if `TX_STATE` changed.
    fn poll_key_wait(&mut self, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let Some(s) = self.key_wait.take() else { return false };
        let before = self.tx_state();
        // A latched first element keeps the key (T-B10-51).
        let still = self.still(s, true);
        // Through the relays, as at the edge: they were in place and settled when it started.
        let ctx = if self.relays.is_some() { KeyContext { rf_path_ready: true, ..*ctx } } else { *ctx };
        // The sequence goes on: the key of A3.1a stays when it started.
        let since = self.key_wait_since;
        let keyed = still && self.try_key_from(s, since, now, tx, &ctx, rf);
        if !keyed && self.key_wait.is_none() {
            // Released, refused by the rule, or failed on the board: given up. A CWX edge given
            // up blocks the keyer until both paddles are released, as a refused edge (A3.9a item 3).
            if s == Source::Cwx {
                self.cwx_blocked = true;
                self.first_press = None;
            }
            self.key_failed = still;
            self.give_up_key(s, tx, rf);
        } else if keyed && s == Source::Ptt {
            self.cwx_ready = !self.req.cwx_request();
        } else if keyed && self.settle_is_wait {
            // The settle that played item 3's wait has ended with the press held: from here it is
            // the first element, sent whole (B10.5a item 4), as a press inside the sequence is.
            self.latch_first_press(Some(s), true);
        }
        self.tx_state() != before
    }

    /// The press in force latched as the first element (iambic CWX only, `s` the key's source;
    /// B10.5a item 4, spec 6775dca2): at a key under way, unless the key sequence's settle is
    /// still A3.9a item 3's wait for it (`settle_is_wait`), or once that settle has ended
    /// (`settle_ended`; T-B10-51 (2), spec 9308a1ad). Out of line: one body for its three callers.
    #[inline(never)]
    fn latch_first_press(&mut self, s: Option<Source>, settle_ended: bool) {
        if self.duc.iambic && s == Some(Source::Cwx) && (settle_ended || !self.settle_is_wait) {
            self.first_press = Some((self.req.dot, self.req.dash));
        }
    }

    /// A key under way given up (fw's F2): the board unkeys (RF never came on, so at once), the
    /// core ends the transmission, the relays hear the key did not happen, and a tune cycle's wait
    /// ends (A3.9b item 6).
    fn give_up_key(&mut self, s: Source, tx: &mut TxCore, rf: &mut impl RfActuator) {
        rf.unkey();
        tx.unkeyed();
        if let Some(r) = self.relays.as_mut() {
            r.not_keyed();
        }
        if s == Source::Atu {
            self.atu_wait_ended(self.now_ms);
        }
    }

    fn cancel_relay_wait(&mut self) {
        if let Some(s) = self.relay_wait.take() {
            self.first_press = None;
            if let Some(r) = self.relays.as_mut() {
                r.cancel();
            }
            if s == Source::Atu {
                self.atu_wait_ended(self.now_ms);
            }
        }
    }

    /// A tune cycle that ended while it waited for the relays, before RF: unkeyed, not tuned
    /// (A3.9b item 6: `ATU_STATE` 4), and the repeat time runs from now.
    fn atu_wait_ended(&mut self, now: u64) {
        self.atu_state = ATU_FAILED;
        self.atu_tuned = false;
        self.atu_word = None;
        self.atu_last_end = Some(now);
    }

    pub fn set_region(&mut self, region: u8) {
        self.region = region;
    }

    /// The TX frequency of the next High Priority packet (A3.9): followed while keyed if it
    /// needs the same RF-path state; outside the ranges it unkeys with reason 4 and limit id
    /// `LIMIT_TX_FREQ`, in another state with reason 6, before it applies; arm kept. With CW
    /// break-in, keyed includes the hang delay.
    fn tx_frequency(&mut self, w: u32, tx: &mut TxCore, rf: &mut impl RfActuator) {
        let hz = phase_to_hz(w);
        // A key under way on the board (fw's F2) set its relays for the TX state of the frequency
        // it started at: a DUC0 that needs another TX state (or none) gives it up, the board
        // unkeying at once (RF never came on), as a waiting edge is refused (A3.9a item 3).
        if self.tx_hz.and_then(|h| self.state_of(h)) != self.state_of(hz)
            && let Some(s) = self.key_wait.take()
        {
            self.give_up_key(s, tx, rf);
        }
        // A3.9a item 3: during a wait, a DUC0 that needs another TX state (or none) refuses it.
        if self.relay_wait.is_some() {
            match self.state_of(hz) {
                Some(b) => {
                    if let Some(crate::relays::Outcome::Refused(_)) = self.relays.as_mut().and_then(|r| r.tx_state_changed(crate::relays::PathState::Tx(b))) {
                        self.cancel_relay_wait();
                    }
                }
                None => self.cancel_relay_wait(),
            }
        }
        if self.source.is_some() && Some(hz) != self.tx_hz {
            match self.state_of(hz) {
                None => self.unkey_limit(LIMIT_TX_FREQ_ID, tx, rf),
                s if s != self.tx_hz.and_then(|h| self.state_of(h)) => self.unkey(UnkeyReason::Retune, tx, rf),
                _ => {}
            }
        }
        self.tx_hz = Some(hz);
    }

    /// `TX_STATE` (Table B8-2): bit 0 keyed, bit 1 `WARN` active, bit 2 `REDUCE` active, bit 3
    /// last request outside the TX ranges, bit 4 PA disabled by the host, bit 5 inhibit active,
    /// [11:8] source, [23:16] last unkey reason, [31:24] limit id.
    pub fn tx_state(&self) -> u32 {
        let src = match self.source {
            None => 0,
            Some(Source::Ptt) => 1,
            Some(Source::Cwx) => 2,
            Some(Source::Key) => 3,
            Some(Source::Atu) => 4,
        };
        (self.source.is_some() as u32)
            | ((self.limits.warn_active() as u32) << 1)
            | ((self.limits.reduce_active() as u32) << 2)
            | ((self.outside as u32) << 3)
            | (((self.limits.inhibit() != 0) as u32) << 5)
            | ((self.pa_disabled as u32) << 4)
            | (src << 8)
            | ((self.last_unkey as u32) << 16)
            | ((self.limit_id as u32) << 24)
    }

    /// The keyer feeds the transmission: a CWX transmission (break-in set), or the owner's PTT
    /// transmission with break-in clear and CW selected, once the request was 0 after the key.
    #[inline(never)]
    fn keyer_feeds(&self) -> bool {
        match self.source {
            Some(Source::Cwx) => true,
            Some(Source::Ptt) => !self.duc.break_in && self.duc.cw_select && self.cwx_ready,
            _ => false,
        }
    }

    /// The CWX cap ends this transmission (B10.5a; B10.5b item 2.4).
    fn cap_applies(&self) -> bool {
        match self.source {
            Some(Source::Cwx) => true,
            Some(Source::Ptt) => !self.duc.break_in && self.duc.cw_select,
            _ => false,
        }
    }

    fn end(&mut self) {
        self.first_press = None;
        self.cw.stop();
        self.element_on = false;
        // The continuous transmission ended: the SWR cap is released (A3.4a, A3.4d).
        self.limits.transmission_ended();
        // Settings received while keyed apply right after the unkey (B10.5b item 3; B10.6).
        if let Some(p) = self.pending.take() {
            self.duc = p;
            self.duc_generation = self.duc_generation.wrapping_add(1);
        }
    }

    /// Every end of an ATU cycle: tuned or failed, and the 2 s no-op window starts (A3.9b
    /// items 1, 6, 7). Nothing is stored here; where the ATU stores states is HIS-08.
    fn atu_ended(&mut self) {
        if self.source == Some(Source::Atu) {
            self.atu_state = if self.atu_tuned { ATU_TUNED } else { ATU_FAILED };
            // 0100 point 5: the mode becomes 1 (in line) if the cycle ends tuned, and stays as it
            // was otherwise.
            if self.atu_tuned {
                self.atu_mode = 1;
            }
            // 0103 point 2: a cycle that ends tuned replaces the state of the pair for the TX
            // frequency and antenna in use; one that does not changes nothing.
            if let (true, Some(w), Some(b)) = (self.atu_tuned, self.atu_word, self.tx_hz.and_then(tx_state_of)) {
                self.atu_states[b][self.antenna_index()] = Some(w);
            }
            self.atu_word = None;
            self.atu_tuned = false;
            self.atu_last_end = Some(self.now_ms);
        }
    }

    fn unkey(&mut self, why: UnkeyReason, tx: &mut TxCore, rf: &mut impl RfActuator) {
        self.first_press = None;
        if let Some(s) = self.key_wait.take() {
            self.give_up_key(s, tx, rf);
        }
        self.atu_ended();
        // RF commanded up to now ends here: "RF while not keyed" blanks t_blank from this moment
        // (A3.9a item 6). A CW transmission in its hang delay has no element on, so its RF ended
        // at the element's end (run_keyer), not here.
        if self.rf_commanded_now() {
            self.limits.rf_ended(self.now_ms);
        }
        if self.source.take().is_some() {
            // No relay moves until RF is gone (A3.9a item 1); then back to the receive state.
            self.relays_unkey();
            rf.unkey();
            tx.unkeyed();
            self.last_unkey = why as u8;
            self.limit_id = 0;
            self.end();
        }
    }

    /// `UNKEY` by a limit: reason 4 with its id (Table B8-2, B8-3).
    fn unkey_limit(&mut self, id: u8, tx: &mut TxCore, rf: &mut impl RfActuator) {
        if self.source.is_some() {
            self.unkey(UnkeyReason::Limit, tx, rf);
            self.limit_id = id;
            self.tripped |= 1 << id;
            self.trips = self.trips.saturating_add(1);
        }
    }

    /// `LIMIT_STATUS` (Table B8-2): bits 0-15 limiting (`WARN`, `REDUCE`: none of those limits
    /// exists yet, they need the sensors, P-SEN-1), bits 16 + n tripped since the last TX
    /// request.
    pub fn limit_status(&self) -> u32 {
        (self.tripped as u32) << 16 | self.limits.limit_status()
    }

    fn try_key(&mut self, s: Source, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        self.try_key_from(s, now, now, tx, ctx, rf)
    }

    /// [`Self::try_key`] for a key sequence that started at `since` (the key of A3.1a; `now` for
    /// a new one).
    fn try_key_from(&mut self, s: Source, since: u64, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        // An inhibit of Table A3-2 refuses the key, not latched (A3.1a; TX_STATE bit 5); so does
        // a TX path with no PEP estimate on a mean-only radio (A3.4c). Every source here is fed
        // through the DUC by the firmware, so it has an estimate (a path without one: HIS-18).
        if self.limits.inhibit() != 0 || !self.limits.may_key(true) {
            return false;
        }
        // PA enable (General byte 58 bit 0; B10.10): the key needs both the caller's word and
        // this path's own (`TX_STATE` bit 4, cleared by `pa_enable(false)` and every session end
        // or takeover), so the two can never disagree in the direction of a key.
        let ctx = &KeyContext { pa_enabled: ctx.pa_enabled && !self.pa_disabled, ..*ctx };
        // The stored tuned state of the band and antenna, or bypass (0103), at every key but a
        // tune cycle's, before RF. With ATU_MODE 0 (bypass, 0100) nothing is recalled.
        let recall = (s != Source::Atu).then(|| if self.atu_mode == 1 { self.atu_stored() } else { None });
        let keyed = {
            // Bit 3 reports a request refused for its frequency; a request refused earlier
            // (not calibrated, not armed) says nothing about the frequency.
            let permit = match tx.tx_request(s, ctx) {
                Ok(p) => p,
                Err(e) => {
                    if e == Refusal::Arm(ArmReject::Inhibited) {
                        self.outside = !ctx.freq_in_range;
                    }
                    return false;
                }
            };
            // 0085 (a): the drive cap from P-PWR-1 is set at the key, before RF. Known and within
            // 0085 ("at every key"; fw review F6): a session LIMIT_FWD_POWER that lowers L during a
            // transmission lowers this cap only at the next key; until then the forward-power
            // row's closed loop (REDUCE, then UNKEY) is the only bound at the new L.
            // L for the band: the session or built-in limit, and the band's own (built-in band
            // maximum and C-3, fw review M1); a band the key path has no limit for gives 0.
            let band = self.tx_hz.and_then(|h| self.state_of(h)).map_or(0, |b| self.band_limit_mw[b]);
            // P-PWR-1 for the band in use (0085), when the board gave the stored set's maps.
            if self.drive_maps.is_some() {
                self.drive_map = self.band_drive_map();
            }
            // No class declared: a tune cycle is a constant carrier, capped at L; anything else
            // takes the AM bound, the strictest (fw review L4).
            let class = ctx.class.unwrap_or(if s == Source::Atu { crate::limits::ModeClass::CwFm } else { crate::limits::ModeClass::Am });
            self.drive_cap = match (self.measurement, &self.drive_map) {
                // 0105 item 4: before P-PWR-1 no drive is known to stay below a power, so under the
                // flag the drive is capped at the flag's drive cap (at most 25, about 10 % of full
                // scale, at the first setting); the closed loop and the band caps stay.
                (Some((_, cap)), None) => cap,
                _ => crate::drive::drive_cap(self.drive_map.as_ref(), ctx.limit_mw.min(band), class),
            };
            // The forward-power row judges this transmission against the same L and class
            // (A3.4c): its samples carry them (on_sample).
            (self.key_limit_mw, self.key_class) = (ctx.limit_mw.min(band), Some(class));
            if let Some(r) = recall {
                rf.atu_recall(r);
            }
            // The drive in force for this source, capped as above, before the key sequence (M4
            // S2-3): the board writes it at the sequence's RF step, before RF.
            rf.drive_level(self.drive_of(Some(s)));
            rf.key_timing(self.relays.as_ref().map(|r| r.timing()));
            rf.key(&permit)
        };
        self.outside = false;
        if keyed {
            self.key_wait = None;
            self.source = Some(s);
            self.keyed_at = since;
            // PTT with DUC I&Q: RF is commanded from the key up to the last non-zero sample, and
            // with none fed yet "RF while not keyed" runs from t_blank after the key (A3.9a item
            // 6), not at the key's first reading (emu, T-A3-73 on 1aa884f7: fault 10 50 µs after it).
            // Whether the keyer feeds it needs cwx_ready as the key sets it: here, before the
            // check (the callers set the same after the key; fw-m2's T1: read before, it was the
            // last transmission's, and a keyer-fed PTT got the blanking too).
            if s == Source::Ptt {
                self.cwx_ready = !self.req.cwx_request();
            }
            if s == Source::Ptt && !self.keyer_feeds() {
                self.limits.rf_ended(now);
            }
            // A key whose RF the keyer forms (CWX, or PTT the keyer feeds): its mark, and with it
            // "RF commanded" (on_sample: element_on), starts in the pass that keys, before any
            // sample. Before, a key landing at its settle's end (poll_key_wait, in tick_key after
            // the tick) left element_on false until the next run_keyer, and that pass's
            // tick_limits read the RF step's forward power as RF while not keyed (emu's T-A3-11
            // break-in on 0b86cc4f: FAULT 10 0.8 ms after the RF step, the dot held; gate's
            // item 7). No blanking from the key: the keyer's elements decide (fw-m2's T1).
            if self.keyer_feeds() {
                self.run_keyer(now, rf);
            }
            self.last_unkey = 0;
            self.limit_id = 0;
        } else if rf.key_pending() {
            // The board's key sequence runs over passes: the core keeps the transmission, and the
            // key goes on at the next pass (poll_relays), or is given up (fw's F2).
            self.key_wait = Some(s);
            self.key_wait_since = since;
        } else {
            tx.unkeyed();
        }
        keyed
    }

    // Out of line: one body for its callers (the tick, the High Priority packet, a keyer-fed key).
    #[inline(never)]
    fn run_keyer(&mut self, now: u64, rf: &mut impl Keyer) {
        let active = self.source.is_some();
        let (d, a) = if active && self.keyer_feeds() && !self.cwx_blocked { (self.req.dot, self.req.dash) } else { (false, false) };
        // The latched first element, at the key's first step (T-B10-51; B10.5a item 4): its
        // paddle as if still held, so the mark starts now with its full length.
        let (d, a) = match (active, self.first_press) {
            (true, Some((pd, pa))) if self.keyer_feeds() && !self.cwx_blocked => {
                self.first_press = None;
                (d || pd, a || pa)
            }
            _ => (d, a),
        };
        // The keyer stepped at this tick (the default), or by the board's keyer timer at its
        // edges, read back as the mirror (Keyer::cw_sync).
        rf.cw_sync(&mut self.cw, &CwInputs { active, dot: d, dash: a, duc: &self.duc, duc_generation: self.duc_generation, now_us: now.saturating_mul(1000) });
        let on = active && self.cw.mark_on();
        if on != self.element_on {
            self.element_on = on;
            rf.cw_element(on);
            if !on {
                // The element's RF ended at the keyer timer's edge (A3.9a item 6): t_blank counts
                // from there, in whole ms upward, not from this tick, up to a tick period later
                // (gate's item 7: no masking gap beyond the detection time).
                let end = self.cw.last_mark_end_us().map_or(now, |e| e.div_ceil(1000).min(now));
                self.limits.rf_ended(end);
            }
        }
    }

    /// Whether RF is commanded now as `on_sample` judges it, with DUC I&Q taken as not silent:
    /// a PTT transmission fed by the host's I&Q is taken to carry RF up to its unkey.
    fn rf_commanded_now(&self) -> bool {
        match self.source {
            None => false,
            Some(Source::Cwx) => self.element_on,
            Some(Source::Ptt) if self.keyer_feeds() => self.element_on,
            Some(Source::Ptt) | Some(Source::Key) | Some(Source::Atu) => true,
        }
    }

    /// A DUC-specific packet from the owner (B10.6). While keyed, the hang delay included, it is
    /// deferred to the unkey (B10.5b item 3). Returns what was clamped, for the log (A1.7).
    pub fn on_duc_specific(&mut self, p: &[u8]) -> Clamped {
        let (s, clamped) = DucSettings::parse(p);
        self.set_duc(s, clamped);
        clamped
    }

    /// Settings from a DUC-specific packet already parsed (a set-up packet taken at the session
    /// start, B5.1a item 2), with the same deferral while keyed.
    pub fn set_duc(&mut self, s: DucSettings, clamped: Clamped) {
        self.cw_hang_clamped += clamped.hang.is_some() as u64;
        self.cw_speed_clamped += clamped.speed.is_some() as u64;
        self.cw_hang_last = clamped.hang.unwrap_or(self.cw_hang_last);
        self.cw_speed_last = clamped.speed.unwrap_or(self.cw_speed_last);
        if self.source.is_some() {
            self.pending = Some(s);
        } else {
            self.duc = s;
            self.duc_generation = self.duc_generation.wrapping_add(1);
        }
    }

    /// One sensor sample through the limits of Table A3-2 (limits.rs). `keyed` and
    /// `rf_commanded` are filled in here from the key path: RF is commanded while keyed, except
    /// in a CW element gap (the keyer's element off) and, with DUC I&Q, after the last non-zero
    /// sample (`iq_silent`, from the caller). An `UNKEY` unkeys with reason 4 and the limit id; a
    /// fault is returned for the caller to enter (A3.5; the arm then drops with reason 6, never
    /// 0x40 + id). Returns whether `TX_STATE` changed, and the fault and the drive actions.
    pub fn on_sample(&mut self, s: crate::limits::Sample, iq_silent: bool, tx: &mut TxCore, rf: &mut impl Keyer) -> SampleResult {
        let out = self.on_sample_inner(s, iq_silent, tx, rf);
        self.sync_relays(rf);
        out
    }

    fn on_sample_inner(&mut self, mut s: crate::limits::Sample, iq_silent: bool, tx: &mut TxCore, rf: &mut impl Keyer) -> SampleResult {
        let before = (self.tx_state(), self.limit_status());
        s.keyed = self.source.is_some();
        // The forward-power row's L and class: those of the key in force (A3.4c, Table A3-3).
        // Without them a keyed sample is the row's internal error (fault 19, INTERNAL_ERROR): the
        // board's samples carried neither, so the emu-keys build's live row unkeyed every
        // transmission at its first window (emu, T-A3-80 on 7b9b77bd).
        if s.keyed {
            (s.fwd_limit_mw, s.class) = (self.key_limit_mw, self.key_class);
        }
        self.last_fwd_mw = s.fwd_mw;
        // Record tx bit 4 (0090 item 1): the TX core's calibration.
        s.tx_calibrated = tx.calibrated();
        s.rf_commanded = match self.source {
            None => false,
            Some(Source::Cwx) => self.element_on,
            Some(Source::Ptt) if self.keyer_feeds() => self.element_on,
            Some(Source::Ptt) => !iq_silent,
            Some(Source::Key) | Some(Source::Atu) => true,
        };
        let trips = self.limits.trips();
        let o = self.limits.step(&s);
        // TX_ARM_STATE reads 2 while armed and an inhibit stands (Table B8-2).
        tx.set_inhibit(self.limits.inhibit() != 0);
        self.trips = self.trips.saturating_add(self.limits.trips() - trips);
        if let (Some(id), None) = (o.unkey, o.fault)
            && self.source.is_some()
        {
            self.unkey(UnkeyReason::Limit, tx, rf);
            self.limit_id = id;
        }
        self.fold_reduce(o.cap_mw, o.lower_drive);
        SampleResult { changed: (self.tx_state(), self.limit_status()) != before, fault: o.fault, cap_mw: o.cap_mw, lower_drive: o.lower_drive }
    }

    /// A PTT transmission fed by the host's DUC I&Q: the I&Q has been silent (only zero samples)
    /// since its last non-zero sample at `at_ms`, where commanded RF ended, so t_blank of "RF
    /// while not keyed" counts from there, not from the last read with I&Q (A3.9a item 6; T-A3-57;
    /// PLAN 23). The board calls it on each read with the I&Q silent. Nothing for other sources.
    pub fn iq_rf_ended(&mut self, at_ms: u64) {
        if self.source == Some(Source::Ptt) && !self.keyer_feeds() {
            self.limits.rf_ended(at_ms);
        }
    }

    /// `PA_OVERTEMP`'s condition is gone (A3.5 "Clearing"; never while pending).
    pub fn pa_overtemp_gone(&self) -> bool {
        self.limits.pa_overtemp_gone()
    }

    /// `LIMIT_INHIBIT` (Table B8-2).
    pub fn limit_inhibit(&self) -> u32 {
        self.limits.inhibit()
    }

    /// An arm was confirmed at `now`: `t_ref` of the 10 ms edge rule when no packet of the session
    /// had the bit at 1 (B11.6a).
    pub fn arm_confirmed(&mut self, now: u64) {
        self.order.arm_confirmed(now);
    }

    /// A High Priority packet from the owner (B10.1, B10.5b). Returns true if `TX_STATE` changed.
    pub fn on_high_priority(&mut self, r: Requests, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let out = self.on_high_priority_inner(r, now, tx, ctx, rf);
        self.sync_relays(rf);
        out
    }

    fn on_high_priority_inner(&mut self, r: Requests, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> bool {
        let before = self.tx_state();
        self.now_ms = now;
        // Stale packets (B11.6a): a discarded packet has no effect, the keyed timeout runs on,
        // except that a 0 of the request the radio is keyed by releases it (reason 1, arm kept).
        // A key waiting under A3.9a item 3 (relays settling) counts as keyed here too.
        let v = self.order.on_packet(r.seq, now, r.ptt, r.cwx_request(), self.keyed_by());
        if !v.act {
            if v.release {
                self.unkey(UnkeyReason::Released, tx, rf);
            }
            return self.tx_state() != before;
        }
        self.last_hp_ms = now;
        self.dot_since = if r.dot { self.dot_since.or(Some(now)) } else { None };
        self.dash_since = if r.dash { self.dash_since.or(Some(now)) } else { None };
        if !r.dot && !r.dash {
            self.cwx_blocked = false;
        }
        self.req = r;
        if let Some(d) = r.drive {
            self.host_drive = d;
        }
        // A frequency that comes with the edge is applied first (A3.9a item 3).
        if let Some(w) = r.duc0 {
            self.tx_frequency(w, tx, rf);
        }
        if self.source == Some(Source::Ptt) && !r.ptt {
            self.unkey(UnkeyReason::Released, tx, rf);
        }
        if self.source == Some(Source::Ptt) && !r.cwx_request() {
            self.cwx_ready = true;
        }
        // Edges as the order filter accepts them (the 10 ms rule unnumbered; none in a
        // resynchronising packet; B11.6a).
        let ptt_edge = v.ptt_edge;
        let cwx_edge = v.cwx_edge;
        if ptt_edge || cwx_edge {
            // A new TX request: the trips of LIMIT_STATUS count from here (Table B8-2).
            self.tripped = 0;
            self.limits.new_request();
            // The forward-power reduction recovers at the next TX request (Table A3-2), not at a
            // change of source within one transmission (0086 point 4).
            if self.source.is_none() {
                self.reduce_lowered = None;
                self.reduce_by_fwd = false;
            }
        }
        match self.source {
            None if ptt_edge => {
                // A DUC-specific refusal (EER, format) refuses PTT, CW selected or not (B10.5b
                // item 2.6); not latched.
                if !self.duc.refused() && self.key_or_wait(Source::Ptt, now, tx, ctx, rf) {
                    self.cwx_ready = !r.cwx_request();
                }
            }
            None if cwx_edge && !self.cwx_blocked => {
                // CWX keys by itself only with break-in set and a keyer speed (B10.5b item 1,
                // Table B10-1); otherwise it forms no RF and is not latched (item 2.5).
                let ok = self.duc.break_in && self.duc.speed_wpm != 0 && self.key_or_wait(Source::Cwx, now, tx, ctx, rf);
                // A CWX edge that waits for the relays, or whose key sequence runs over passes on
                // the board (key_wait, fw's F2), is not refused (yet): poll_relays decides (emu
                // ek43 on 8f62d9e2: taken as refused, the keyer got no paddle bits, no element and
                // no hang delay).
                if !ok && self.relay_wait != Some(Source::Cwx) && self.key_wait != Some(Source::Cwx) {
                    self.cwx_blocked = true;
                }
                // The key sequence of A3.9a item 4 has started (the board's sequence runs over
                // passes): in iambic mode the press is latched as the first element, sent whole
                // once RF is enabled whatever the paddles do (B10.5a item 4, spec 6775dca2;
                // emu's T-B10-51 on f0d1c1f5). Not in item 3's wait (the relays' t_settle), where
                // a released paddle forms no element; not for a straight key.
                if !ok {
                    self.latch_first_press(self.key_wait, false);
                }
            }
            // Break-in set: a CWX paddle edge during a PTT transmission is refused for that
            // element and the keyer stops (B10.5b item 1). Break-in clear without CW selected:
            // refused, no RF (item 2.3). A PTT edge during a CW transmission, its hang delay
            // included, is refused and not latched (item 1): nothing to do.
            Some(Source::Ptt) if cwx_edge && (self.duc.break_in || !self.duc.cw_select) => {
                self.cwx_blocked = true;
            }
            _ => {}
        }
        self.prev = r;
        self.run_keyer(now, rf);
        self.tx_state() != before
    }

    /// The keyer, the hang delay and the time supervision while keyed (B10.5, B10.5a, B10.5b,
    /// Table A3-2). Call at least every millisecond for the element timing; the unkey bounds
    /// allow 10 ms. Returns true if `TX_STATE` changed.
    pub fn tick(&mut self, now: u64, keyed_timeout_ms: u32, max_tx_ms: u32, tx: &mut TxCore, rf: &mut impl Keyer) -> bool {
        let out = self.tick_inner(now, keyed_timeout_ms, max_tx_ms, tx, rf);
        self.sync_relays(rf);
        out
    }

    fn tick_inner(&mut self, now: u64, keyed_timeout_ms: u32, max_tx_ms: u32, tx: &mut TxCore, rf: &mut impl Keyer) -> bool {
        self.now_ms = now;
        // An unkey waiting for RF to be gone goes on at every pass, keyed or not (F3).
        rf.unkey_poll(now, self.last_fwd_mw);
        let Some(s) = self.source else { return false };
        self.run_keyer(now, rf);
        // DAC channel 1 follows the drive in force at every pass while keyed (0086 point 4: byte
        // 345, REDUCE and the fold-back caps; M4 S2-3).
        rf.drive_level(self.drive_in_force());
        let atu_over = tx.atu_params().is_some_and(|p| now.saturating_sub(self.atu_since) > p.time_limit_ms as u64);
        let held_over = |since: Option<u64>| since.is_some_and(|t| now.saturating_sub(t) > CWX_CAP_MS);
        if now.saturating_sub(self.last_hp_ms) > keyed_timeout_ms as u64 {
            // Also during the hang delay; it ends the hang delay (B10.5).
            self.unkey(UnkeyReason::KeyedTimeout, tx, rf);
        } else if self.cap_applies() && (held_over(self.dot_since) || held_over(self.dash_since)) {
            self.unkey(UnkeyReason::CwxCap, tx, rf);
            self.cwx_blocked = true;
        } else if s == Source::Atu && atu_over {
            // The ATU tune time (`LIMIT_ATU_TIME`), before the tuner's next step.
            self.unkey_limit(LIMIT_ATU_TIME_ID, tx, rf);
        } else if let (Source::Atu, Some(tuned)) = (s, if s == Source::Atu { rf.atu_step(now) } else { None }) {
            // The cycle ends unkeyed in every case (A3.9b item 6); ended by itself: reason 11.
            self.atu_tuned = tuned;
            if tuned {
                self.atu_word = Some(rf.atu_result());
            }
            self.unkey(UnkeyReason::AtuEnded, tx, rf);
        } else if now.saturating_sub(self.keyed_at) > max_tx_ms as u64 {
            self.unkey_limit(LIMIT_TX_TIME_ID, tx, rf);
        } else if s == Source::Cwx
            && !self.cw.element_due(self.duc.mode_b)
            && !self.req.dot
            && !self.req.dash
            && self.cw.last_mark_end_us().is_none_or(|e| now.saturating_mul(1000) >= e.saturating_add(self.duc.hang_ms as u64 * 1000))
        {
            // End of the hang delay, counted from the last mark's end (its key-off), the space
            // after it included (B10.5b; spec's reading of 21 Dec, emu's T-A3-51: counted from
            // the space's end it ended one space late): the CW transmission ends (A3.4d). A paddle
            // held, a mark on, or a mode B memory keeps it.
            self.unkey(UnkeyReason::Released, tx, rf);
        } else {
            return false;
        }
        true
    }

    /// The underrun check applies: the TX source is PTT and its RF is DUC I&Q, i.e. not the
    /// keyer's with break-in clear and CW selected (B10.5; B10.5b item 2.3).
    /// Whether RF is commanded now by the keyer's CW waveform or the tune carrier, a constant
    /// envelope (on, or off in a CW element gap): the crest factor's input for a transmission
    /// whose RF the DUC I&Q does not carry (A3.4c). Meaningless for DUC I&Q ([`Self::duc_iq_in_use`]).
    pub fn envelope_on(&self) -> bool {
        self.rf_commanded_now()
    }

    pub fn duc_iq_in_use(&self) -> bool {
        self.source == Some(Source::Ptt) && !(!self.duc.break_in && self.duc.cw_select)
    }

    /// [`Self::duc_iq_in_use`] from the key sequence's first step on: the source of the key in
    /// force or of the one under way (its relay settle, its key wait). The keyed interval beside a
    /// DUC stream starts there (A3.9a item 4; spec db509927): DDC0's reason-15 pause, and port
    /// 1029 first (B10.7 "DDC0 beside a DUC stream" items 1 and 2), so DDC0 loses nothing in the
    /// settle (emu's DUC FIFO rerun on dedd9601: 25 packets lost in the first 44 ms).
    pub fn duc_iq_in_use_from_the_sequence(&self) -> bool {
        self.source.or(self.relay_wait).or(self.key_wait) == Some(Source::Ptt) && !(!self.duc.break_in && self.duc.cw_select)
    }

    /// The DUC FIFO underflow check (B10.5): an underflow lasting longer than the underrun time,
    /// bounded by `KEYED_TIMEOUT`, unkeys with reason 3, arm kept. `since` is the start of the
    /// underflow. Returns true if `TX_STATE` changed.
    pub fn underrun(&mut self, now: u64, since: Option<u64>, underrun_ms: u32, keyed_timeout_ms: u32, tx: &mut TxCore, rf: &mut impl RfActuator) -> bool {
        let limit = underrun_ms.min(keyed_timeout_ms) as u64;
        if self.duc_iq_in_use() && since.is_some_and(|s| now.saturating_sub(s) > limit) {
            self.unkey(UnkeyReason::Underrun, tx, rf);
            return true;
        }
        false
    }

    /// The antenna in use, for the tuned states (0103; `ANT_SELECT` of 0099 once P-ANT-1 is set).
    pub fn set_antenna(&mut self, a: u8) {
        self.antenna = a;
    }

    fn antenna_index(&self) -> usize {
        (self.antenna.max(1) as usize - 1).min(ATU_ANTENNAS - 1)
    }

    /// The tuned state stored for the TX frequency and antenna in use (0103); `None`: bypass.
    pub fn atu_stored(&self) -> Option<u32> {
        let b = tx_state_of(self.tx_hz?)?;
        self.atu_states[b][self.antenna_index()]
    }

    /// `ATU_STATE` (Table B8-2): 5 (unknown) until the ATU parameters are set (P-ATU-1; 0032).
    pub fn atu_state(&self, tx: &TxCore) -> u32 {
        if tx.atu_params().is_none() { ATU_UNKNOWN as u32 } else { self.atu_state as u32 }
    }

    /// `ATU_TUNE` in force: 1 while a cycle runs.
    pub fn atu_tune_in_force(&self) -> u32 {
        (self.source == Some(Source::Atu) || self.relay_wait == Some(Source::Atu) || self.key_wait == Some(Source::Atu)) as u32
    }

    /// An owner's `ATU_TUNE` write (Table B8-2; A3.9b item 1). `BUSY`, `NOT_OWNER` come before
    /// this; then `BAD_VALUE`, `NOT_CALIBRATED`, `NOT_ARMED`, the no-op, `KEYED`, `NOT_KEYABLE`.
    /// None is latched. 0 is always accepted: it aborts a running cycle, else changes nothing.
    pub fn atu_tune(&mut self, v: u32, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> Result<AtuWrite, WriteReject> {
        let out = self.atu_tune_inner(v, now, tx, ctx, rf);
        self.sync_relays(rf);
        out
    }

    fn atu_tune_inner(&mut self, v: u32, now: u64, tx: &mut TxCore, ctx: &KeyContext, rf: &mut impl Keyer) -> Result<AtuWrite, WriteReject> {
        self.now_ms = now;
        match v {
            0 if self.source == Some(Source::Atu) => {
                self.unkey(UnkeyReason::Released, tx, rf);
                Ok(AtuWrite::Aborted)
            }
            // Aborted while the cycle waits for the relays (A3.9b items 2, 6): no key, ended.
            0 if self.relay_wait == Some(Source::Atu) => {
                self.cancel_relay_wait();
                Ok(AtuWrite::Aborted)
            }
            // Aborted while its key is under way on the board (fw's F2): given up, the board
            // unkeys at once (RF never came on), the cycle ends not tuned.
            0 if self.key_wait == Some(Source::Atu) => {
                self.key_wait = None;
                self.give_up_key(Source::Atu, tx, rf);
                Ok(AtuWrite::Aborted)
            }
            0 => Ok(AtuWrite::Nothing),
            1 => {
                self.tripped = 0;
                if tx.atu_params().is_none() {
                    return Err(WriteReject::NotCalibrated);
                }
                if tx.state() != ArmState::Armed {
                    return Err(WriteReject::NotArmed);
                }
                if self.source == Some(Source::Atu) || self.relay_wait == Some(Source::Atu) || self.key_wait == Some(Source::Atu) || self.atu_last_end.is_some_and(|e| now.saturating_sub(e) < ATU_REPEAT_MS) {
                    return Ok(AtuWrite::NoOp);
                }
                // An edge waiting for the relays counts as keyed (A3.9a item 3; T-A3-56), and so
                // does a key under way on the board (fw's F2).
                if self.source.is_some() || self.relay_wait.is_some() || self.key_wait.is_some() || ctx.keyed_by_other {
                    return Err(WriteReject::Keyed);
                }
                // A3.9b item 2: through the relays to the TX state of the TX frequency in force,
                // RF only once they have settled (A3.9a items 2, 3; T-A3-56's M4 half).
                let before = (self.atu_state, self.atu_tuned, self.atu_since);
                self.atu_state = ATU_TUNING;
                self.atu_tuned = false;
                self.atu_since = now;
                // Started also when its key is under way on the board (fw's F2): it goes on at the
                // next pass (poll_relays), or is given up there.
                if !self.key_or_wait(Source::Atu, now, tx, ctx, rf) && self.relay_wait != Some(Source::Atu) && self.key_wait != Some(Source::Atu) {
                    (self.atu_state, self.atu_tuned, self.atu_since) = before;
                    return Err(WriteReject::NotKeyable);
                }
                Ok(AtuWrite::Started)
            }
            _ => Err(WriteReject::BadValue),
        }
    }

    /// A High Priority packet of the owner with the run bit clear (0108 (a)): it takes part in
    /// B11.6a's numbering like any packet acted on, read with PTT and CWX at 0, and none of its
    /// other fields is applied (DUC0, drive, the front end). Returns true if it is acted on: the
    /// session stops (B5.4). In numbered mode a stale one is discarded with no effect (B11.1) and
    /// the session runs on; as any discarded packet, its PTT or CWX at 0 still releases the
    /// request the radio is keyed by (reason 1, arm kept).
    pub fn stop_packet(&mut self, seq: u32, now: u64, tx: &mut TxCore, rf: &mut impl RfActuator) -> bool {
        self.now_ms = now;
        let v = self.order.on_packet(seq, now, false, false, self.keyed_by());
        if !v.act && v.release {
            self.unkey(UnkeyReason::Released, tx, rf);
        }
        v.act
    }

    /// General byte 58 bit [0] (B10.10): clearing it while keyed unkeys; setting it never keys.
    pub fn pa_enable(&mut self, enabled: bool, tx: &mut TxCore, rf: &mut impl RfActuator) -> bool {
        let before = self.tx_state();
        self.pa_disabled = !enabled;
        if !enabled {
            self.unkey(UnkeyReason::PaDisabled, tx, rf);
        }
        self.tx_state() != before
    }

    /// An owner's change to an RF-path relay (A3.9; the antenna, the ATU in/out, the RX front
    /// end: 0099, 0100, 0101). Refused with `KEYED` while keyed, an ATU cycle included.
    /// In a gap between CW elements (CWX keyed, in its hang delay, no element on) it ends the hang
    /// delay first (`TX_STATE` unkey reason 6) and is then applied: `Ok`.
    pub fn rf_path_change(&mut self, tx: &mut TxCore, rf: &mut impl RfActuator) -> Result<(), WriteReject> {
        match self.source {
            // A3.9a item 3: a change of the RF path during the bounded wait refuses the waiting
            // request, not latched, and applies (T-A3-30).
            None if self.relay_wait.is_some() => {
                self.refuse_relay_wait();
                Ok(())
            }
            // A key under way on the board (fw's F2; the T/R lines already in TX): refused as a
            // waiting edge is, the board unkeying at once (RF never came on), then applied.
            None if self.key_wait.is_some() => {
                if let Some(s) = self.key_wait.take() {
                    self.give_up_key(s, tx, rf);
                }
                Ok(())
            }
            None => Ok(()),
            Some(Source::Cwx) if !self.element_on => {
                self.unkey(UnkeyReason::Retune, tx, rf);
                Ok(())
            }
            Some(_) => Err(WriteReject::Keyed),
        }
    }

    /// `ATU_MODE` in force (0100): 0 bypass, 1 in line; 0 until P-ATU-1 is set.
    pub fn atu_mode(&self, tx: &TxCore) -> u32 {
        if tx.atu_params().is_none() { 0 } else { self.atu_mode as u32 }
    }

    /// An owner's `ATU_MODE` write (0100 (a)): `BAD_VALUE` for anything but 0 and 1;
    /// `NOT_CALIBRATED` until P-ATU-1 is set; an RF-path relay of A3.9 (`KEYED` while keyed and
    /// during a tune cycle; in a CW gap the hang delay ends first, reason 6). A change sets
    /// `ATU_STATE` to 0 or 1, which also ends a standing 4 (A3.9b item 7). In line means the stored
    /// tuned state for the frequency in use (0103), or bypass where none is stored.
    pub fn atu_mode_write(&mut self, v: u32, tx: &mut TxCore, rf: &mut impl RfActuator) -> Result<(), WriteReject> {
        if v > 1 {
            return Err(WriteReject::BadValue);
        }
        if tx.atu_params().is_none() {
            return Err(WriteReject::NotCalibrated);
        }
        self.rf_path_change(tx, rf)?;
        self.atu_mode = v as u8;
        self.atu_state = if v == 1 { ATU_IN_LINE } else { ATU_BYPASS };
        Ok(())
    }

    /// Another host starts the next session (0100 point 5; B5.2): the ATU is bypassed. The same
    /// host and a takeover keep the mode.
    pub fn atu_mode_default(&mut self) {
        if self.atu_mode != 0 {
            self.atu_mode = 0;
            self.atu_state = ATU_BYPASS;
        }
    }

    /// `TX_MODE_CLASS` changed (A3.9c): unkey first, then the new class applies.
    pub fn mode_class_changed(&mut self, tx: &mut TxCore, rf: &mut impl RfActuator) -> bool {
        let k = self.source.is_some();
        self.unkey(UnkeyReason::ModeClass, tx, rf);
        k
    }

    /// The arm was dropped (Table A3-1); [`TxCore::drop`] has already unkeyed.
    pub fn arm_dropped(&mut self) -> bool {
        // A drop unkeys too: commanded RF ends here, t_blank counts from now (A3.9a item 6), as
        // in unkey(); a session end and a takeover come this way (T-A3-44).
        if self.rf_commanded_now() {
            self.limits.rf_ended(self.now_ms);
        }
        self.atu_ended();
        self.cancel_relay_wait();
        // A key under way: TxCore::drop has unkeyed the board already (the core held the
        // transmission), so only the relays and the wait are left to end (fw's F2).
        if self.key_wait.take().is_some()
            && let Some(r) = self.relays.as_mut()
        {
            r.not_keyed();
        }
        if self.source.is_some() {
            self.relays_unkey();
        }
        if self.source.take().is_some() {
            self.last_unkey = UnkeyReason::ArmDropped as u8;
            self.limit_id = 0;
            self.end();
            return true;
        }
        // A key that failed on the board at its key, given up since the last fault check with its request still
        // held: the fault entry's drop is why it ended (T-A3-79: unkey reason 5 at the key too).
        if core::mem::take(&mut self.key_failed) {
            self.last_unkey = UnkeyReason::ArmDropped as u8;
            self.limit_id = 0;
            return true;
        }
        false
    }

    /// The board's fault check has run (P2::sync_faults): a failed key's mark, if its fault entry
    /// did not take it ([`Self::arm_dropped`]), ends here, so a later drop does not report it.
    pub fn faults_synced(&mut self) {
        self.key_failed = false;
    }

    /// Session end or takeover: request levels and the TX frequency forgotten, PA enable cleared, DUC-specific
    /// settings back to their power-on values (A3.6a, Table A3-4).
    pub fn session_end(&mut self) {
        let keep = (self.last_unkey, self.limit_id, self.cw_hang_clamped, self.cw_speed_clamped, self.cw_hang_last, self.cw_speed_last);
        let atu = (self.atu_state, self.atu_last_end, self.now_ms, self.atu_mode);
        let limits = (self.tripped, self.trips, self.region, self.closed);
        // The band limits and the drive map are the configuration's and the radio's: kept.
        let drive = (self.band_limit_mw, self.drive_map, self.drive_maps);
        // The tuned states and the antenna are the radio's (0103): kept over a session end.
        let tuned = (self.atu_states, self.antenna);
        // The relays are the radio's: where they are stays; a waiting edge ends, not latched.
        self.cancel_relay_wait();
        // relay_out too: the relays' frame on the board stays as it was, so no frame is re-sent for
        // the state they already hold (T-A3-81's unkey 399).
        let relays = (self.relays, self.last_fwd_mw, self.rx_state, self.relay_out);
        // The measurement flag is kept until the board clears it everywhere (measurement::sync,
        // g7250_radio::mgmt::write::flag_sync): reset here, the server's cap set it again (fw-m2's
        // review of 648b2a1). Its limits (self.limits, kept) go with it.
        let (measurement, cal_rows, overrides) = (self.measurement, self.cal_rows, self.limit_overrides);
        let mut order = self.order;
        order.session_start();
        let lim = self.limits;
        *self = KeyPath::new();
        // The sensor limits are the radio's: inhibits, caps' state and counts stay.
        self.limits = lim;
        (self.tripped, self.trips, self.region, self.closed) = limits;
        (self.band_limit_mw, self.drive_map, self.drive_maps) = drive;
        // Every session starts, and every takeover restarts, unnumbered; the counters stay.
        self.order = order;
        (self.last_unkey, self.limit_id, self.cw_hang_clamped, self.cw_speed_clamped, self.cw_hang_last, self.cw_speed_last) = keep;
        // ATU_STATE is the radio's: it stays until the next cycle or an in/out change (A3.9b).
        (self.atu_state, self.atu_last_end, self.now_ms, self.atu_mode) = atu;
        (self.atu_states, self.antenna) = tuned;
        (self.relays, self.last_fwd_mw, self.rx_state, self.relay_out) = relays;
        (self.measurement, self.cal_rows, self.limit_overrides) = (measurement, cal_rows, overrides);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tx::{ARM_MAGIC, ArmContext, ArmOutcome, MEASURED, Measured};
    // The host tests of the radio-target M3 tests (PLAN 23), with these helpers: keypath/tests/radio.rs.
    mod radio;
    // The host tests of the M4 tests (T-B10), the key path's part: keypath/tests/b10.rs.
    mod b10;

    #[derive(Default)]
    struct Rf {
        log: std::vec::Vec<&'static str>,
        /// The tuner's next answer (A3.9b).
        atu: Option<bool>,
        /// The tuned state a cycle leaves, and the recalls at each key (0103).
        atu_word: u32,
        recalls: std::vec::Vec<Option<u32>>,
        /// Each drive given (M4 S2-3), with the length of `log` at that moment.
        drives: std::vec::Vec<(usize, u8)>,
        /// Each relay state given (M4 S2-5).
        relay_states: std::vec::Vec<crate::relays::PathState>,
        /// Each key timing given, with the length of `log` at that moment (M4 S2-4).
        timings: std::vec::Vec<(usize, Option<crate::relays::Timing>)>,
        /// Each pass's unkey poll: the time and the forward power given (F3).
        unkey_polls: std::vec::Vec<(u64, Option<u32>)>,
        /// How many more keys answer "under way" (fw's F2), and whether one is.
        pending: u32,
        under_way: bool,
        /// The board drops a run under way at the next key (the emulator's identity gone).
        drop_run: bool,
        /// The board's unkey sequence still holds SEND (T-A3-76).
        unkey_held: bool,
        /// A model of the board's keyer timer (board cw_timer.rs on CwShared; T-B10-51): the
        /// inputs synced, the keyer stepped there, and the mirror read after that step, or (with
        /// `stale_mirror`) before it, as the board did before the fix.
        timer: Option<crate::cw_timer::CwShared>,
        stale_mirror: bool,
        /// The board's key sequence settles the relays (`Keyer::key_settles`; the emulator keying
        /// build).
        settles: bool,
    }
    impl RfActuator for Rf {
        fn unkey(&mut self) {
            self.log.push("unkey");
            self.under_way = false;
        }
    }
    impl Keyer for Rf {
        fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
            self.log.push("key");
            if self.drop_run {
                self.under_way = false;
                return false;
            }
            self.under_way = self.pending > 0;
            if self.under_way {
                self.pending -= 1;
                return false;
            }
            true
        }
        fn key_pending(&self) -> bool {
            self.under_way
        }
        fn unkey_pending(&self) -> bool {
            self.unkey_held
        }
        fn key_settles(&self) -> bool {
            self.settles
        }
        fn cw_sync(&mut self, cw: &mut crate::cw::CwKeyer, i: &CwInputs<'_>) {
            let Some(c) = self.timer.as_mut() else {
                if i.active {
                    cw.step_us(i.now_us, i.dot, i.dash, i.duc);
                }
                return;
            };
            let (before, _, _) = c.sync(i.active, i.dot, i.dash, i.duc, i.duc_generation);
            let snap = c.snapshot();
            let (k, on, _) = crate::cw_timer::step(&snap, i.now_us);
            let _ = c.commit(&snap, k, on);
            *cw = if self.stale_mirror { before } else { c.keyer() };
        }
        fn cw_element(&mut self, on: bool) {
            self.log.push(if on { "on" } else { "off" });
        }
        fn atu_step(&mut self, _now: u64) -> Option<bool> {
            self.atu.take()
        }
        fn atu_result(&mut self) -> u32 {
            self.atu_word
        }
        fn atu_recall(&mut self, state: Option<u32>) {
            self.recalls.push(state);
        }
        fn drive_level(&mut self, level: u8) {
            self.drives.push((self.log.len(), level));
        }
        fn relay_state(&mut self, state: crate::relays::PathState) {
            self.relay_states.push(state);
        }
        fn key_timing(&mut self, timing: Option<crate::relays::Timing>) {
            self.timings.push((self.log.len(), timing));
        }
        fn unkey_poll(&mut self, now_ms: u64, fwd_mw: Option<u32>) {
            self.unkey_polls.push((now_ms, fwd_mw));
        }
    }

    fn measured() -> Measured {
        Measured {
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
            atu: None,
        }
    }
    fn ctx() -> KeyContext {
        KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() }
    }
    fn armed() -> TxCore {
        let mut c = TxCore::new(1, &measured());
        let v = c.token() ^ ARM_MAGIC;
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        assert_eq!(c.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Armed);
        c
    }
    fn ptt(on: bool) -> Requests {
        Requests { ptt: on, ..Default::default() }
    }
    fn cwx(dot: bool, dash: bool) -> Requests {
        Requests { cwx: true, dot, dash, ..Default::default() }
    }
    /// A DUC-specific packet: byte 5 flags, speed, hang delay.
    fn duc(b5: u8, wpm: u8, hang: u16) -> [u8; 60] {
        let mut p = [0u8; 60];
        p[5] = b5;
        p[9] = wpm;
        p[11..13].copy_from_slice(&hang.to_be_bytes());
        p
    }
    const BREAK_IN: u8 = 0x80;
    const CW: u8 = 0x02;
    const IAMBIC: u8 = 0x08;

    fn path() -> (TxCore, KeyPath, Rf) {
        let mut tx = armed();
        let mut k = KeyPath::new();
        k.set_closed_bands(0); // open, as the board sets it at start
        k.set_band_limits([u32::MAX; TX_RANGES.len()]); // no band limit: the board sets the real ones
        let mut rf = Rf::default();
        k.pa_enable(true, &mut tx, &mut rf);
        (tx, k, rf)
    }

    /// High Priority every 10 ms and a tick every ms, from `from` to `to`.
    fn drive(k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, from: u64, to: u64, r: impl Fn(u64) -> Requests) {
        for t in from..to {
            if t % 10 == 0 {
                k.on_high_priority(r(t), t, tx, &ctx(), rf);
            }
            k.tick(t, 500, 300_000, tx, rf);
        }
    }

    /// The board's pin side of a key, as main.rs's BoardSequence and SPI2/SPI1 writers take it:
    /// every call recorded.
    #[cfg(not(feature = "emu-keys"))]
    #[derive(Default)]
    struct Pins(std::vec::Vec<&'static str>);
    #[cfg(not(feature = "emu-keys"))]
    impl crate::keyseq::SeqActuator for Pins {
        fn pins_out(&mut self) {
            self.0.push("pins_out");
        }
        fn pins_back(&mut self) {
            self.0.push("pins_back");
        }
        fn key_step(&mut self, _s: crate::keyseq::KeyStep) -> bool {
            self.0.push("key_step");
            true
        }
        fn unkey_step(&mut self, _s: crate::keyseq::UnkeyStep) {
            self.0.push("unkey_step");
        }
        fn bias_safe(&mut self) {
            self.0.push("bias_safe");
        }
    }

    /// The board's Keyer as main.rs gives it to the key path, for a release (and every build but
    /// the emulator keying one): its key runs keyseq's KeyRun with the facts in force
    /// (keyseq::IN_FORCE), the drive goes through the board's DriveWriter (a code only past the
    /// RF step), and a relay state through ChainALatch with a release's chain A bits (main.rs
    /// CHAIN_A_BITS: none, P-RF-1 not measured).
    #[cfg(not(feature = "emu-keys"))]
    #[derive(Default)]
    struct Board {
        pins: Pins,
        run: crate::keyseq::KeyRun,
        timing: Option<crate::relays::Timing>,
        writer: crate::keyseq::DriveWriter,
        chain_a: crate::keyseq::ChainALatch,
        keys: u32,
        stops: std::vec::Vec<crate::keyseq::KeyStop>,
        codes: std::vec::Vec<u16>,
        frames: std::vec::Vec<u8>,
        unkeys: u32,
    }
    #[cfg(not(feature = "emu-keys"))]
    impl RfActuator for Board {
        fn unkey(&mut self) {
            self.unkeys += 1;
        }
    }
    #[cfg(not(feature = "emu-keys"))]
    impl Keyer for Board {
        fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
            self.keys += 1;
            match self.run.start(&crate::keyseq::IN_FORCE, self.timing.as_ref(), &mut self.pins, 0) {
                Ok(crate::keyseq::KeyProgress::Keyed) => true,
                Ok(crate::keyseq::KeyProgress::Pending) => false,
                Err(e) => {
                    self.stops.push(e);
                    false
                }
            }
        }
        fn key_pending(&self) -> bool {
            self.run.pending()
        }
        fn cw_element(&mut self, _on: bool) {}
        fn atu_step(&mut self, _now: u64) -> Option<bool> {
            None
        }
        fn drive_level(&mut self, level: u8) {
            if let Some(c) = self.writer.set(level) {
                self.codes.push(c);
            }
        }
        fn relay_state(&mut self, state: crate::relays::PathState) {
            if let Some(f) = self.chain_a.on_state(state, &[None; TX_RANGES.len()]) {
                self.frames.push(f);
            }
        }
        fn key_timing(&mut self, timing: Option<crate::relays::Timing>) {
            self.timing = timing;
        }
    }

    /// Gate 535's (A): in a release (every build but the emulator keying one) FactsPending refuses
    /// each key path, PTT, CWX and the network key (Source::Key) alike, before any pin moves: no
    /// pins out, no key step (bias, chain A, T/R, SEND, RF), no unkey step, no drive code, no
    /// chain A frame. With and without the relays (P-RF-2/3 given or not), so with the key
    /// timing given too.
    #[cfg(not(feature = "emu-keys"))]
    #[test]
    fn in_a_release_facts_pending_refuses_ptt_cwx_and_the_network_key_before_any_pin_moves_gate_535_a() {
        let hz = 14_050_000u64;
        let check = |b: &Board, what: &str| {
            assert!(b.keys > 0, "{what}: the board's key was asked");
            assert!(!b.stops.is_empty() && b.stops.iter().all(|e| *e == crate::keyseq::KeyStop::FactsPending), "{what}: {:?}", b.stops);
            assert!(b.pins.0.is_empty(), "{what}: no pin moved: {:?}", b.pins.0);
            assert!(b.codes.is_empty() && b.frames.is_empty() && b.unkeys == 0, "{what}: drive {:?}, chain A {:?}, unkeys {}", b.codes, b.frames, b.unkeys);
        };
        for with_relays in [false, true] {
            for which in ["PTT", "CWX"] {
                let (mut tx, mut k, _) = path();
                let mut b = Board::default();
                if with_relays {
                    k.set_relays(Some(relays()));
                }
                k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
                let req = |t: u64| {
                    let on = t < 150;
                    let r = if which == "PTT" { ptt(on) } else { cwx(on, false) };
                    Requests { duc0: Some(word(hz)), drive: Some(255), ..r }
                };
                for t in 0..300u64 {
                    if t % 10 == 0 {
                        k.on_high_priority(req(t), t, &mut tx, &ctx(), &mut b);
                    }
                    k.tick(t, 500, 300_000, &mut tx, &mut b);
                    k.poll_relays(t, &mut tx, &ctx(), &mut b);
                }
                assert_eq!(k.tx_state() & 1, 0, "{which}: never keyed");
                check(&b, which);
            }
        }
        // The network key, the ATU's tune key and every other source: the board's key is the
        // same for all (main.rs Keyer::key), and FactsPending refuses it before any step. The
        // tune key's permit needs the ATU's parameters (tx.rs: NotCalibrated without), given
        // here for every source (gate 542's N1).
        for s in [Source::Ptt, Source::Cwx, Source::Key, Source::Atu] {
            let m = Measured { atu: Some(crate::tx::AtuParams { time_limit_ms: 10_000 }), ..measured() };
            let mut tx = TxCore::new(1, &m);
            let v = tx.token() ^ ARM_MAGIC;
            let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
            assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Armed);
            let mut b = Board { timing: Some(relays().timing()), ..Default::default() };
            let permit = tx.tx_request(s, &ctx()).expect("a permit: armed, in range, PA enabled");
            assert!(!b.key(&permit));
            check(&b, &format!("{s:?}"));
        }
    }

    #[test]
    fn this_build_keys_nothing_and_never_calls_the_keyer() {
        // The lock is closed: every edge, every source, every DUC setting refused; the keyer is
        // never called.
        let mut tx = TxCore::new(1, &MEASURED);
        let mut k = KeyPath::new();
        k.set_closed_bands(0); // open, as the board sets it at start
        k.set_band_limits([u32::MAX; TX_RANGES.len()]); // no band limit: the board sets the real ones
        let mut rf = Rf::default();
        for i in 0..40u64 {
            if i % 7 == 0 {
                k.on_duc_specific(&duc(if i % 2 == 0 { BREAK_IN | CW | IAMBIC } else { CW }, 20, 100));
            }
            let r = Requests { ptt: i % 2 == 0, cwx: true, dot: i % 3 == 0, dash: i % 4 == 0, seq: 0, drive: None, duc0: Some(word(14_100_000 + i * 1000)) };
            k.on_high_priority(r, i * 10, &mut tx, &ctx(), &mut rf);
            k.tick(i * 10 + 5, 500, 300_000, &mut tx, &mut rf);
        }
        assert!(rf.log.is_empty());
        assert!(k.keyed().is_none() && tx.keyed().is_none());
        assert_eq!(k.tx_state() & 0x0000_0F01, 0);
    }

    #[test]
    fn ptt_edge_keys_release_unkeys_and_a_held_bit_never_keys() {
        let (mut tx, mut k, mut rf) = path();
        assert!(k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf));
        assert_eq!(k.tx_state() & 0xF01, 0x101);
        assert!(k.on_high_priority(ptt(false), 50, &mut tx, &ctx(), &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        assert_eq!(rf.log, ["key", "unkey"]);
        // A refused edge is not latched: PTT stays 1 while the frequency comes into range.
        let mut bad = ctx();
        bad.freq_in_range = false;
        k.on_high_priority(ptt(true), 100, &mut tx, &bad, &mut rf);
        assert_eq!(k.tx_state() & 0b1001, 0b1000); // bit 3: last request outside the ranges
        k.on_high_priority(ptt(true), 150, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        assert_eq!(rf.log.len(), 2);
    }

    #[test]
    fn a_key_under_way_goes_on_at_the_next_pass_with_bit_0_clear_meanwhile_f2() {
        // fw's F2: the board's key sequence settles over passes; the edge is kept, the core holds
        // the transmission, and the next pass keys it with a new permit.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 2;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.tx_state() & 1, 0, "not keyed yet");
        assert!(k.keyed().is_none() && tx.keyed().is_some(), "the core holds the transmission");
        assert!(!k.poll_relays(2, &mut tx, &ctx(), &mut rf), "still under way: TX_STATE unchanged");
        assert_eq!(k.tx_state() & 1, 0);
        assert!(k.poll_relays(4, &mut tx, &ctx(), &mut rf), "keyed at the third key call");
        assert_eq!(k.tx_state() & 0xF01, 0x101);
        assert_eq!(rf.log, ["key", "key", "key"]);
        // Keyed now: a pass asks nothing more of the board.
        k.poll_relays(6, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 3);
        // The release unkeys as for any key.
        k.on_high_priority(ptt(false), 8, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key", "key", "key", "unkey"]);
    }

    #[test]
    fn a_dot_held_through_the_relays_settle_and_released_inside_the_key_sequence_is_sent_whole_t_b10_51_break_in() {
        // tb's break-in case: byte 5 iambic and break-in, 20 wpm, DUC0 in another band than the
        // receive state (the relays switch, t_settle 10 ms), a dot held 30 ms; the key sequence
        // runs over several calls on the board, so the release falls inside it. One whole 60 ms
        // dot on the board's timer model. A dot released inside the settle forms none.
        let dot = |on: bool| Requests { duc0: Some(word(14_050_000)), ..cwx(on, false) };
        for (release, mark) in [(30u64, 60u64), (5, 0)] {
            let (mut tx, mut k, mut rf) = path();
            k.set_relays(Some(relays()));
            rf.timer = Some(crate::cw_timer::CwShared::new());
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 500));
            rf.pending = 30;
            k.on_high_priority(dot(true), 0, &mut tx, &ctx(), &mut rf);
            assert_eq!(k.relay_wait(), Some(Source::Cwx), "the relays switch first");
            let mut on_ms = 0u64;
            let (mut mark_end, mut unkeyed_at) = (None, None);
            let mut released = false;
            let mut t = 1u64;
            while t < 900 {
                if !released && t >= release {
                    k.on_high_priority(dot(false), t, &mut tx, &ctx(), &mut rf);
                    released = true;
                }
                k.poll_relays(t, &mut tx, &ctx(), &mut rf);
                // The keyed timeout well past the hang (the bench's keepalives keep it in a run).
                k.tick(t, 5_000, 300_000, &mut tx, &mut rf);
                if rf.timer.as_ref().is_some_and(|c| c.out()) {
                    on_ms += 1;
                } else if on_ms > 0 && mark_end.is_none() {
                    mark_end = Some(t);
                }
                if released && unkeyed_at.is_none() && k.keyed().is_none() && !k.keyed_or_keying() && t > 50 {
                    unkeyed_at = Some(t);
                }
                t += 1;
            }
            assert_eq!(on_ms, mark, "released at {release} ms");
            if mark > 0 {
                // Keyed, the relays held at TX, through the 500 ms hang delay from the mark's end
                // (B10.5b), then unkeyed with reason Released.
                let (end, off) = (mark_end.expect("the mark ended"), unkeyed_at.expect("unkeyed after the hang"));
                assert!(off >= end + 499 && off <= end + 501, "the hang delay from the mark's end: {end} to {off}");
                assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
            }
        }
    }

    /// What one T-B10-51 (2) run gave ([`settle_run`]).
    struct SettleRun {
        on_ms: u64,
        ever_keyed: bool,
        mark_end: Option<u64>,
        unkeyed_at: Option<u64>,
        k: KeyPath,
        tx: TxCore,
        rf: Rf,
    }

    /// One press of `req(true)` at 0 ms that needs the TX state of 14.05 MHz, on the emulator
    /// keying build's model: the board's key sequence settles the relays (`Keyer::key_settles`)
    /// and answers keyed at its 21st call, the pass at 20 ms (the settle's end). `moves`: the
    /// relays start at a receive state (a band change: their settle is A3.9a item 3's wait for the
    /// edge), else already at that TX state (the board leaves them there after a key). `events`:
    /// (ms, request, after the pass): the packet acted on before that ms's pass, or after it.
    /// Break-in, 20 wpm (dot 60 ms), hang delay 500 ms; `iambic` or a straight key.
    fn settle_run(moves: bool, iambic: bool, req: fn(bool) -> Requests, events: &[(u64, bool, bool)]) -> SettleRun {
        let hz = 14_050_000u64;
        let (mut tx, mut k, mut rf) = path();
        let b = k.state_of(hz).expect("a TX state");
        let start = if moves { crate::relays::PathState::Rx(0) } else { crate::relays::PathState::Tx(b) };
        let timing = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 5_000 } };
        k.set_relays(Some(crate::relays::Relays::new(timing, start)));
        rf.settles = true;
        rf.timer = Some(crate::cw_timer::CwShared::new());
        k.on_duc_specific(&duc(BREAK_IN | if iambic { IAMBIC } else { 0 }, 20, 500));
        rf.pending = 20;
        let with_f = |r: Requests| Requests { duc0: Some(word(hz)), ..r };
        k.on_high_priority(with_f(req(true)), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), None, "no wait of its own: the key sequence settles the relays");
        assert!(k.keyed_or_keying() && k.keyed().is_none(), "the key sequence under way");
        let mut r = SettleRun { on_ms: 0, ever_keyed: false, mark_end: None, unkeyed_at: None, k, tx, rf };
        let mut last_req = true;
        for t in 1..1_200u64 {
            for &(at, on, after) in events {
                if at == t && !after {
                    r.k.on_high_priority(with_f(req(on)), t, &mut r.tx, &ctx(), &mut r.rf);
                    last_req = on;
                }
            }
            r.k.poll_relays(t, &mut r.tx, &ctx(), &mut r.rf);
            for &(at, on, after) in events {
                if at == t && after {
                    r.k.on_high_priority(with_f(req(on)), t, &mut r.tx, &ctx(), &mut r.rf);
                    last_req = on;
                }
            }
            r.k.tick(t, 5_000, 300_000, &mut r.tx, &mut r.rf);
            r.ever_keyed |= r.k.keyed().is_some();
            if r.rf.timer.as_ref().is_some_and(|c| c.out()) {
                r.on_ms += 1;
            } else if r.on_ms > 0 && r.mark_end.is_none() {
                r.mark_end = Some(t);
            }
            if !last_req && r.unkeyed_at.is_none() && !r.k.keyed_or_keying() {
                r.unkeyed_at = Some(t);
            }
        }
        r
    }

    #[test]
    fn with_the_key_sequence_settling_a_band_change_a_dot_released_before_its_settle_ends_forms_nothing_t_b10_51_2() {
        // emu's T-B10-51 (2) on 0cec9687 (B1 lane c): since 13777f6f the emulator keying build's
        // key sequence settles the relays, so a band change's t_settle is its settle step, which
        // is A3.9a item 3's wait for the edge (spec 9308a1ad; gate 453 (1)). Released 5 ms in, or
        // just before the pass that finds the settle ended (the board's KeyRun judges that end in
        // us at its pass; a release acted on before that pass, even by 1 us, is before it): no RF,
        // no element, nothing latched, given up at that pass.
        for at in [5u64, 20] {
            let r = settle_run(true, true, |on| cwx(on, false), &[(at, false, false)]);
            assert_eq!(r.on_ms, 0, "released at {at} ms, before the settle's end: no element");
            assert!(!r.ever_keyed && !r.rf.log.contains(&"on"), "no RF ({at})");
            assert!(r.k.first_press.is_none() && !r.k.keyed_or_keying(), "nothing latched, given up ({at})");
            assert_eq!(r.unkeyed_at, Some(at), "given up at the pass of the release ({at})");
            assert_eq!(r.k.tx_state() & 1, 0);
        }
        // The next press is a fresh edge: 10 ms or more after the last packet at 1 (B11.6a), after
        // a packet with both paddles at 0 that followed the give-up (the host's next packet; the
        // given-up edge blocks the keyer until then, as a refused one, A3.9a item 3). The relays
        // are at its TX state by then (commanded at 0, settled at 10 ms): no move, its own dot.
        let r = settle_run(true, true, |on| cwx(on, false), &[(5, false, false), (50, false, false), (100, true, false), (105, false, false)]);
        assert_eq!(r.on_ms, 60, "the next press keys by itself and sends its own whole dot");
        let end = r.mark_end.expect("its mark ended");
        assert!(end >= 100 + 60, "the element is the new press's, not the first one's: ends at {end}");
    }

    #[test]
    fn with_the_key_sequence_settling_a_band_change_a_dot_held_past_its_settle_is_sent_whole_and_the_key_ends_after_the_hang_t_b10_51_2() {
        // Held past the settle's end (released at 30 ms), or released at the settle's end after
        // the pass that found it ended (20 ms, the side named: that pass keys and latches the
        // press, so the release comes inside the sequence's last steps): one whole 60 ms dot from
        // the key, then the hang delay (500 ms) from the mark's end and the unkey, reason
        // Released, not kept keyed (emu's trace: unkey 385 ms after the release, the hang).
        for at in [30u64, 20] {
            let r = settle_run(true, true, |on| cwx(on, false), &[(at, false, true)]);
            assert_eq!(r.on_ms, 60, "released at {at} ms after the pass: the dot whole");
            let (end, off) = (r.mark_end.expect("the mark ended"), r.unkeyed_at.expect("unkeyed after the hang"));
            assert!(off >= end + 499 && off <= end + 501, "the hang delay from the mark's end: {end} to {off} ({at})");
            assert!(!r.k.keyed_or_keying());
            assert_eq!(r.k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        }
    }

    #[test]
    fn a_second_press_in_the_same_settle_after_a_release_follows_the_edge_rule_never_a_latched_first_t_b10_51_2() {
        // Released at 5 ms (given up), pressed again at 8 ms in what was the same settle: 8 ms after
        // the last packet at 1, so not an edge (B11.6a, A3.1a): nothing keys, nothing is latched.
        let r = settle_run(true, true, |on| cwx(on, false), &[(5, false, false), (8, true, false), (300, false, false)]);
        assert_eq!(r.on_ms, 0, "no element");
        assert!(!r.ever_keyed && r.k.first_press.is_none() && !r.k.keyed_or_keying());
        // Pressed again at 16 ms, after the host's next packet at 0 (10 ms): an edge (16 ms after
        // the last packet at 1, at 0), which keys by itself through its own sequence, its own whole
        // dot; never the first press latched.
        let r = settle_run(true, true, |on| cwx(on, false), &[(5, false, false), (10, false, false), (16, true, false), (19, false, false)]);
        assert_eq!(r.on_ms, 60, "its own dot, through its own key sequence");
        assert!(r.mark_end.expect("ended") >= 16 + 60);
    }

    #[test]
    fn without_a_band_change_or_with_iambic_clear_the_first_element_rules_are_unchanged_t_b10_51() {
        // Gate 453 (2): no relay move, a dot released 5 ms in, inside the key sequence: sent whole.
        let r = settle_run(false, true, |on| cwx(on, false), &[(5, false, false)]);
        assert_eq!(r.on_ms, 60, "no band change: the short dot sent whole");
        // Iambic clear (a straight key): released before RF on, no RF, with or without a move.
        for moves in [false, true] {
            let r = settle_run(moves, false, |on| cwx(on, false), &[(5, false, false)]);
            assert!(r.on_ms == 0 && !r.ever_keyed, "straight key released before RF: no RF ({moves})");
        }
    }

    #[test]
    fn ptt_with_a_band_change_released_during_the_settle_gives_no_rf_t_b10_51_2() {
        // Gate 453 (3): a PTT edge with a band change, released 5 ms into the key sequence's
        // settle (its item 3 wait): given up, no RF; held past it, keyed.
        let r = settle_run(true, false, ptt, &[(5, false, false)]);
        assert!(!r.ever_keyed && !r.k.keyed_or_keying(), "no RF");
        assert_eq!(r.k.tx_state() & 1, 0);
        let r = settle_run(true, false, ptt, &[(40, false, false)]);
        assert!(r.ever_keyed, "held past the settle: keyed");
    }

    #[test]
    fn with_the_board_s_keyer_timer_a_dot_keyed_at_once_and_released_after_10_ms_is_sent_whole_t_b10_51() {
        // T-B10-51's break-in case as emu's rerun on 6185106c may run it: the key lands at once (no
        // relay settle, no key wait), the dot is released 10 ms later; iambic, so the started
        // element is sent whole (60 ms at 20 wpm), on the board's timer model.
        for pending in [0u32, 1] {
            let (mut tx, mut k, mut rf) = path();
            rf.timer = Some(crate::cw_timer::CwShared::new());
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
            rf.pending = pending;
            k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
            let mut t = 0u64;
            while k.keyed().is_none() && t < 50 {
                t += 1;
                k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            }
            let key_at = t;
            assert_eq!(k.keyed(), Some(Source::Cwx), "keyed (pending {pending})");
            let mut on_ms = 0u64;
            let mut released = false;
            while k.keyed().is_some() && t < key_at + 600 {
                if !released && t >= key_at + 10 {
                    k.on_high_priority(cwx(false, false), t, &mut tx, &ctx(), &mut rf);
                    released = true;
                }
                k.tick(t, 500, 300_000, &mut tx, &mut rf);
                if rf.timer.as_ref().is_some_and(|c| c.out()) {
                    on_ms += 1;
                }
                t += 1;
            }
            assert_eq!(on_ms, 60, "one whole 60 ms dot (pending {pending}, keyed at {key_at})");
        }
    }

    #[test]
    fn with_the_board_s_keyer_timer_a_dot_released_inside_the_key_sequence_is_sent_whole_t_b10_51() {
        // T-B10-51 case (1) and break-in, as the board runs the keyer: CwShared on the timer
        // (board cw_timer.rs), the key path reading its mirror. With the mirror read after the
        // timer's step (the fix), the latched dot is sent whole; with the copy from before the step
        // (the board before the fix), the key path saw CWX released with nothing sent and ended
        // the key at once: the 10 us mark of emu's count.
        for stale in [false, true] {
            let (mut tx, mut k, mut rf) = path();
            rf.timer = Some(crate::cw_timer::CwShared::new());
            rf.stale_mirror = stale;
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
            rf.pending = 3;
            k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
            k.poll_relays(5, &mut tx, &ctx(), &mut rf);
            k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
            k.poll_relays(15, &mut tx, &ctx(), &mut rf);
            assert!(k.poll_relays(21, &mut tx, &ctx(), &mut rf), "keyed at 21 ms");
            let mut on_ms = 0u64;
            let mut t = 21;
            while k.keyed().is_some() && t < 600 {
                k.tick(t, 500, 300_000, &mut tx, &mut rf);
                if rf.timer.as_ref().is_some_and(|c| c.out()) {
                    on_ms += 1;
                }
                t += 1;
            }
            // With the stale copy too, since the keyer now starts in the pass that keys
            // (try_key_from; emu's T-A3-11 break-in on 0b86cc4f): that first sync reads the copy
            // from before the step, the next tick the step's mark, and the release is judged
            // only then. The mirror's order stays pinned (forbidden.rs: cw_timer::sync's
            // pend-then-read), the case the stale copy cut short before.
            let _ = stale;
            assert_eq!(on_ms, 60, "one whole 60 ms dot from the key");
            assert_eq!(t - 1, 21 + 60 + 200, "unkeyed at the mark's end plus the hang delay");
        }
    }

    /// emu's T-B10-51 on f0d1c1f5 (spec: the first element is delayed whole, B10.5a items 4 and
    /// 6): break-in, iambic, 20 wpm, a press released while the board's key sequence still runs.
    /// The key is kept, and once in force the keyer gives the press's element in full: one 60 ms
    /// dot, or one 180 ms dash, from the key; then the hang delay from its end and Released.
    #[test]
    fn a_press_released_inside_the_key_sequence_gives_its_whole_first_element_t_b10_51() {
        for (dot, mark) in [(true, 60u64), (false, 180)] {
            let (mut tx, mut k, mut rf) = path();
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
            // Answered keyed at the fourth key call (0, 5, 15, 21 ms).
            rf.pending = 3;
            k.on_high_priority(cwx(dot, !dot), 0, &mut tx, &ctx(), &mut rf);
            assert!(k.keyed().is_none(), "the key sequence runs");
            k.poll_relays(5, &mut tx, &ctx(), &mut rf);
            // Released at 10 ms, before the key is answered: the key is kept.
            k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
            k.poll_relays(15, &mut tx, &ctx(), &mut rf);
            assert!(k.keyed().is_none());
            assert!(k.poll_relays(21, &mut tx, &ctx(), &mut rf), "keyed at 21 ms");
            assert_eq!(k.keyed(), Some(Source::Cwx));
            // From the key: the element on for its whole mark, then off.
            let mut on_ms = Vec::new();
            let mut t = 21;
            while k.keyed().is_some() && t < 600 {
                k.tick(t, 500, 300_000, &mut tx, &mut rf);
                if k.element_on {
                    on_ms.push(t);
                }
                t += 1;
            }
            assert_eq!((on_ms.first().copied(), on_ms.len() as u64), (Some(21), mark), "one whole first element from the key");
            assert_eq!(t - 1, 21 + mark + 200, "unkeyed at the mark's end plus the hang delay");
            assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        }
    }

    /// The latch is iambic only: a straight key released inside the key sequence sends nothing and
    /// the key is given up as before; a key the board drops clears the latch.
    #[test]
    fn a_straight_key_released_inside_the_key_sequence_is_given_up_and_a_dropped_key_clears_the_latch() {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN, 20, 200));
        rf.pending = 2;
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.first_press.is_none(), "straight key: no latch");
        k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
        k.poll_relays(15, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && !k.keyed_or_keying(), "given up");
        assert!(rf.log.contains(&"unkey"));
        // Iambic, the board drops the run: given up, the latch cleared.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        rf.pending = 2;
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.first_press, Some((true, false)));
        rf.drop_run = true;
        k.poll_relays(5, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && k.first_press.is_none(), "dropped: the latch is gone");
    }

    #[test]
    fn the_status_rate_counts_a_key_under_way_as_transmitting_from_the_key_b9_4_emu_ek26() {
        // emu ek26 on 7b0495ca (T-B9-01): no status packet for 16.7 ms of the key sequence, the
        // 1 ms rate started only at the keyed TX_STATE; 0139 point 3 counts from the key.
        let (mut tx, mut k, mut rf) = path();
        assert!(!k.keyed_or_keying(), "unkeyed: the 50 ms rate");
        rf.pending = 2;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && k.keyed_or_keying(), "the key sequence under way: transmitting");
        k.poll_relays(2, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && k.keyed_or_keying(), "still under way");
        k.poll_relays(4, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_some() && k.keyed_or_keying(), "keyed");
        k.on_high_priority(ptt(false), 8, &mut tx, &ctx(), &mut rf);
        assert!(!k.keyed_or_keying(), "unkeyed again");
        // A key given up while under way (released): no longer transmitting.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed_or_keying());
        k.on_high_priority(ptt(false), 2, &mut tx, &ctx(), &mut rf);
        k.poll_relays(4, &mut tx, &ctx(), &mut rf);
        assert!(!k.keyed_or_keying(), "given up");
    }

    #[test]
    fn a_key_under_way_is_given_up_at_a_release_a_refusal_or_a_drop_and_the_board_unkeys_f2() {
        // Released while under way: the next pass gives it up; the board unkeys, the core too.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(false), 2, &mut tx, &ctx(), &mut rf);
        k.poll_relays(4, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key", "unkey"]);
        assert!(k.keyed().is_none() && tx.keyed().is_none());
        assert_eq!(k.tx_state() & 1, 0);
        k.poll_relays(6, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 2, "given up once, nothing after");
        // The key rule fails while under way (here the frequency leaves the ranges): given up.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        let mut bad = ctx();
        bad.freq_in_range = false;
        k.poll_relays(2, &mut tx, &bad, &mut rf);
        assert_eq!(rf.log, ["key", "unkey"]);
        assert!(tx.keyed().is_none());
        // A drop while under way: the core unkeys the board (TxCore::drop), the wait ends.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        tx.drop(crate::tx::DropReason::HostDisarm, &mut rf);
        k.arm_dropped();
        assert_eq!(rf.log, ["key", "unkey"]);
        k.poll_relays(2, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 2, "nothing more after the drop");
    }

    #[test]
    fn a_tune_cycle_under_way_goes_on_at_the_next_pass_without_a_request_held_f2() {
        // The logic sweep of 3d730c04 (keypath.rs, poll_key_wait's `Source::Atu => true`): a tune
        // cycle has no request bit; it runs until aborted, so a pass goes on with it.
        let (mut tx, mut k, mut rf) = atu_path();
        rf.pending = 1;
        k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf).unwrap();
        assert!(k.keyed().is_none(), "under way");
        k.poll_relays(2, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Atu), "keyed at the next pass");
        assert!(!rf.log.contains(&"unkey"), "never given up: {:?}", rf.log);
    }

    #[test]
    fn a_key_under_way_counts_as_keyed_for_atu_tune_and_is_given_up_by_an_abort_a_retune_or_a_path_change_f2() {
        // A tune cycle under way on the board: in force, a second write a no-op; aborted, the board
        // unkeys at once and the cycle ends failed (A3.9b items 1, 6), nothing goes on after it.
        let (mut tx, mut k, mut rf) = atu_path();
        rf.pending = 5;
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!((k.keyed(), k.atu_tune_in_force(), k.atu_state(&tx)), (None, 1, 2), "under way");
        assert_eq!(k.atu_tune(1, 1, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::NoOp));
        assert_eq!(k.atu_tune(0, 2, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
        assert_eq!(rf.log, ["key", "unkey"]);
        assert_eq!((k.atu_tune_in_force(), k.atu_state(&tx)), (0, 4));
        assert!(tx.keyed().is_none());
        k.poll_relays(4, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 2, "nothing after the abort");
        // A PTT key under way counts as keyed: ATU_TUNE gets KEYED (A3.9a item 3; T-A3-56).
        let under_way = |hz: u64| {
            let (mut tx, mut k, mut rf) = atu_path();
            k.on_high_priority(Requests { duc0: Some(word(hz)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
            rf.pending = 5;
            k.on_high_priority(Requests { ptt: true, duc0: Some(word(hz)), ..Default::default() }, 1, &mut tx, &ctx(), &mut rf);
            assert!(k.keyed().is_none() && tx.keyed().is_some(), "under way");
            (tx, k, rf)
        };
        let (mut tx, mut k, mut rf) = under_way(14_100_000);
        assert_eq!(k.atu_tune(1, 2, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
        assert_eq!(rf.log, ["key"], "the key goes on");
        // A DUC0 in the same TX state goes on with it; one in another state gives it up.
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_200_000)), ..Default::default() }, 3, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key"], "same state: goes on");
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(7_100_000)), ..Default::default() }, 4, &mut tx, &ctx(), &mut rf);
        assert_eq!(&rf.log[..2], ["key", "unkey"], "another state: given up");
        assert!(k.keyed().is_none() && tx.keyed().is_none());
        // An RF-path change gives it up and applies.
        let (mut tx, mut k, mut rf) = under_way(14_100_000);
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()));
        assert_eq!(rf.log, ["key", "unkey"]);
        assert!(tx.keyed().is_none());
        k.poll_relays(6, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 2, "nothing after the change");
    }

    #[test]
    fn a_ptt_key_with_the_cw_request_held_does_not_feed_the_keyer_direct_or_under_way() {
        // The logic sweep of 3d730c04 (keypath.rs, `cwx_ready = !...cwx_request()` at the key, on the
        // direct path and on the path of a key under way, F2): with CW selected and break-in clear
        // the keyer feeds a PTT transmission only once the CW request was 0 after the key, so a
        // paddle held at the key starts no element.
        let held = Requests { ptt: true, cwx: true, dot: true, ..Default::default() };
        for pending in [0, 1] {
            let (mut tx, mut k, mut rf) = path();
            k.on_duc_specific(&duc(CW, 20, 0));
            rf.pending = pending;
            k.on_high_priority(held, 0, &mut tx, &ctx(), &mut rf);
            k.poll_relays(2, &mut tx, &ctx(), &mut rf);
            assert_eq!(k.keyed(), Some(Source::Ptt), "pending {pending}");
            k.on_high_priority(held, 4, &mut tx, &ctx(), &mut rf);
            k.tick(6, 500, 300_000, &mut tx, &mut rf);
            assert!(!rf.log.contains(&"on"), "pending {pending}: the held paddle starts no element: {:?}", rf.log);
        }
    }

    #[test]
    fn a_stale_release_gives_a_key_under_way_up_t_b11_16_f2() {
        // The logic sweep of 3d730c04 (keypath.rs, keyed_by's `.or(self.key_wait)`): a stale packet's
        // PTT 0 releases a key under way as it releases a keyed one (B11.6a), so the board unkeys.
        let (mut tx, mut k, mut rf) = path();
        for n in 1..=3 {
            k.on_high_priority(nptt(n, false), n as u64, &mut tx, &ctx(), &mut rf);
        }
        rf.pending = 5;
        k.on_high_priority(nptt(4, true), 100, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && tx.keyed().is_some(), "under way");
        k.on_high_priority(nptt(6, true), 110, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(nptt(5, false), 120, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key", "unkey"], "given up at the stale release");
        assert!(tx.keyed().is_none());
        k.poll_relays(122, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 2, "nothing goes on after it");
    }

    #[test]
    fn a_run_the_board_drops_mid_settle_is_given_up_and_unkeyed_at_once_k1() {
        // fw-m2's K1 on 1f205077: the board drops its run (the emulator's identity gone, without
        // re-applying the safe state); the key path then unkeys at once, so the pins go back in
        // order and the bias record to 0 before the TX path check resumes.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key"]);
        rf.drop_run = true;
        k.poll_relays(2, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log, ["key", "key", "unkey"], "given up at that pass");
        assert!(k.keyed().is_none() && tx.keyed().is_none());
        assert_eq!(k.tx_state() & 1, 0);
        k.poll_relays(4, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.len(), 3, "nothing after");
    }

    /// emu's KT 100 case (an unkey 99.3 ms after the image's read; gate: across the arrival's
    /// phase within a ms tick, both bounds, KT 100 and 500). The board's clocks as they are: the
    /// packet stamped with the floor ms of its read (net.rs read_1027, t.as_millis()), the tick
    /// called with the floor ms of its own time (check_ticked's crate::now_ms()), ticks every
    /// SAFETY_TICK_DUE_US (2 ms) at any phase, up to 5 ms apart. Real times in us: the unkey never
    /// comes at or before KT after the read, and always by KT + 10 ms.
    /// Gate's (3) on the stamp fix: a host model of read_1027's stamp against the arrival. A
    /// check starts (hp_may_read) at `c`; the chip is busy until `c + wait` (a kept 1029 BDMA
    /// read, about 800 us, or a deferred status send, about 60 us, or a preemption by the DRDY
    /// vector, up to 750 us); Sn_RX_RSR is read then, and a datagram that arrived at `a` before
    /// that read is found. The board's stamp is taken right after it, `c + wait + rsr`; the old
    /// one was `c`, before the wait. Over arrival phases inside the wait and tick phases within
    /// the ms: with the board's stamp, never at or before KT after the arrival and always by KT +
    /// 10 ms; with the old stamp, early at some phase (the f82g case).
    #[test]
    fn the_1027_stamp_after_rsr_never_unkeys_before_kt_after_the_arrival_f82g() {
        const RSR_US: u64 = 6;
        let unkey_after = |stamp_us: u64, arrival_us: u64, kt: u32, tick_phase_us: u64| -> u64 {
            let (mut tx, mut k, mut rf) = path();
            k.on_high_priority(ptt(true), stamp_us / 1_000, &mut tx, &ctx(), &mut rf);
            let mut t = stamp_us + tick_phase_us;
            loop {
                k.tick(t / 1_000, kt, 300_000, &mut tx, &mut rf);
                if k.keyed().is_none() {
                    return t - arrival_us;
                }
                t += 2_000;
            }
        };
        for kt in [100u32, 500] {
            for wait_us in [60u64, 750, 800] {
                for check_phase_us in (0..1_000u64).step_by(41) {
                    let c = 9_000_000 + check_phase_us;
                    // The datagram arrives during the wait (or just before the RSR read).
                    for into_wait_us in [1u64, wait_us / 2, wait_us] {
                        let a = c + into_wait_us;
                        let stamp = c + wait_us + RSR_US;
                        assert!(stamp >= a, "the stamp never precedes the arrival");
                        for tick_phase_us in [0u64, 333, 999, 1_000, 1_999] {
                            let after = unkey_after(stamp, a, kt, tick_phase_us);
                            assert!(after > kt as u64 * 1_000, "KT {kt}: {after} us after the arrival (wait {wait_us}, phase {check_phase_us})");
                            assert!(after <= (kt as u64 + 10) * 1_000, "KT {kt}: {after} us, past KT + 10 ms");
                        }
                    }
                }
            }
        }
        // The old stamp (before the wait), the f82g shape: the check at .950 of a ms, the datagram
        // in at 800 us into the wait, a tick on the ms edge KT + 1 ms after the check's ms: the
        // unkey 99.25 ms after the arrival at KT 100, 0.75 ms early. The board's stamp, the same
        // ticks: on time.
        let (c, a) = (9_000_950u64, 9_001_750u64);
        assert_eq!(unkey_after(c, a, 100, 50), 99_250, "the old stamp: early");
        assert!(unkey_after(c + 800 + RSR_US, a, 100, 50) > 100_000, "the stamp after RSR: never early");
    }

    #[test]
    fn keyed_timeout_never_before_kt_after_the_read_at_any_phase_and_by_kt_plus_10_ms() {
        for kt in [100u32, 500] {
            for read_phase_us in (0..1_000u64).step_by(37).chain([0, 1, 999]) {
                for tick_phase_us in (0..2_000u64).step_by(113).chain([0, 999, 1_000, 1_999]) {
                    for gap_us in [2_000u64, 2_500, 5_000] {
                        let (mut tx, mut k, mut rf) = path();
                        let read_us = 7_000_000 + read_phase_us;
                        k.on_high_priority(ptt(true), read_us / 1_000, &mut tx, &ctx(), &mut rf);
                        assert!(k.keyed().is_some());
                        let mut t_us = read_us + tick_phase_us;
                        let unkey_us = loop {
                            k.tick(t_us / 1_000, kt, 300_000, &mut tx, &mut rf);
                            if k.keyed().is_none() {
                                break t_us;
                            }
                            t_us += gap_us;
                            assert!(t_us < read_us + 2_000_000, "no unkey at all");
                        };
                        let after = unkey_us - read_us;
                        assert!(after > kt as u64 * 1_000, "KT {kt}: unkey {after} us after the read (read phase {read_phase_us}, tick phase {tick_phase_us}, gap {gap_us})");
                        assert!(after <= (kt as u64 + 10) * 1_000, "KT {kt}: unkey {after} us after the read, past KT + 10 ms");
                        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::KeyedTimeout as u32);
                    }
                }
            }
        }
    }

    #[test]
    fn keyed_timeout_not_before_and_by_plus_10_ms() {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 1000, &mut tx, &ctx(), &mut rf);
        assert!(!k.tick(1300, 300, 300_000, &mut tx, &mut rf));
        assert!(k.tick(1301, 300, 300_000, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::KeyedTimeout as u32);
        // The arm is kept; a new edge is needed.
        assert!(tx.state() == crate::tx::ArmState::Armed);
        k.on_high_priority(ptt(true), 1400, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
    }

    #[test]
    fn max_tx_time_unkeys_with_limit_id_7() {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        let mut t = 0;
        while t < 60_000 {
            t += 50;
            k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
            k.tick(t, 500, 60_000, &mut tx, &mut rf);
        }
        assert!(k.keyed().is_some());
        k.on_high_priority(ptt(true), 60_001, &mut tx, &ctx(), &mut rf);
        assert!(k.tick(60_001, 500, 60_000, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16, (LIMIT_TX_TIME_ID as u32) << 8 | UnkeyReason::Limit as u32);
    }

    #[test]
    fn the_max_tx_time_counts_from_the_key_of_a3_1a_not_from_the_end_of_the_key_sequence_t_b10_40_emu_ek35() {
        // 0022 §88 item 2: the key sequence (T/R, t_settle, SEND, RF delay) starts at the edge
        // accepted under A3.1a, and the maximum continuous TX time counts from there, not from
        // the moment RF is enabled. A sequence that runs 20 ms over passes: keyed at 20, the
        // limit (1000 ms) still from 0 (emu ek35 on 7b918c61: from the end, 10051.6 ms).
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 2;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none(), "under way");
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none(), "under way");
        k.poll_relays(20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "RF enabled at 20");
        for t in [500u64, 1000] {
            k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
            assert!(!k.tick(t, 500, 1000, &mut tx, &mut rf), "{t}: inside 1000 ms of the key");
        }
        k.on_high_priority(ptt(true), 1001, &mut tx, &ctx(), &mut rf);
        assert!(k.tick(1001, 500, 1000, &mut tx, &mut rf), "1001: past 1000 ms of the key at 0, not of RF at 20");
        assert_eq!(k.tx_state() >> 16, (LIMIT_TX_TIME_ID as u32) << 8 | UnkeyReason::Limit as u32);
        // A key at once (no sequence over passes) still counts from its own pass.
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 5000, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 6000, &mut tx, &ctx(), &mut rf);
        assert!(!k.tick(6000, 5000, 1000, &mut tx, &mut rf));
        assert!(k.tick(6001, 5000, 1000, &mut tx, &mut rf));
    }

    #[test]
    fn break_in_cwx_keys_by_itself_holds_the_hang_delay_and_then_unkeys() {
        let (mut tx, mut k, mut rf) = path();
        // Break-in clear (session start): a CWX edge alone keys nothing.
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        // SF-22: a paddle edge while idle keys and starts the mark in the handling of that
        // packet; what remains of the 5 ms is the board's loop pass.
        let (mut tx2, mut k2, mut rf2) = path();
        k2.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k2.on_high_priority(cwx(true, false), 7, &mut tx2, &ctx(), &mut rf2);
        assert_eq!(rf2.log, ["key", "on"]);
        // One dot (60 ms at 20 wpm), then 200 ms hang after its space.
        drive(&mut k, &mut tx, &mut rf, 20, 600, |t| cwx(t < 40, false));
        assert_eq!(rf.log, ["key", "on", "off", "unkey"]);
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        // A second dot inside the hang delay continues the same transmission.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        drive(&mut k, &mut tx, &mut rf, 0, 800, |t| cwx(t < 20 || (200..220).contains(&t), false));
        assert_eq!(rf.log, ["key", "on", "off", "on", "off", "unkey"]);
    }

    #[test]
    fn a_break_in_cwx_key_whose_sequence_runs_over_passes_forms_elements_and_holds_the_hang_delay_emu_ek43() {
        // emu ek43 on 8f62d9e2-emu-keys (T-B10-46, T-B10-51): the board's key sequence runs over
        // passes (fw's F2), so the edge's key_or_wait returns false with the key under way; the
        // edge was then taken as refused (cwx_blocked), the keyer got no paddle bits until both
        // were released: keyed for the press like a straight key, no element, no hang delay.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 2;
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        // One dot press of 30 ms (T = 60 ms at 20 wpm), High Priority every 10 ms, a pass each ms.
        for t in 0..600u64 {
            if t % 10 == 0 {
                k.on_high_priority(cwx(t < 30, false), t, &mut tx, &ctx(), &mut rf);
            }
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
            if t == 100 {
                assert_eq!(k.keyed(), Some(Source::Cwx), "keyed through the release, the dot's mark and space");
            }
            if t == 250 {
                assert_eq!(k.keyed(), Some(Source::Cwx), "in the hang delay (200 ms after the dot's end)");
            }
        }
        assert_eq!(rf.log, ["key", "key", "key", "on", "off", "unkey"], "one dot formed, then the hang delay, then the unkey");
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        // A CWX key under way that is given up (the board drops its run) still blocks the keyer
        // until both paddles are released, as a refused edge does (A3.9a item 3: not latched).
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 5;
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        rf.drop_run = true;
        k.poll_relays(2, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        assert!(k.cwx_blocked, "given up: blocked until release");
    }

    /// The tick at which the dot's mark ended (its key-off), ms, stepping 1 ms from `t`.
    fn to_mark_end(k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, mut t: u64) -> (u64, u64) {
        while k.cw.last_mark_end_us().is_none() {
            t += 1;
            k.tick(t, 500, 300_000, tx, rf);
            assert!(t < 1000, "the mark ends");
        }
        (t, k.cw.last_mark_end_us().unwrap())
    }

    #[test]
    fn the_hang_delay_ends_the_cw_transmission_exactly_at_its_end_b10_5b() {
        // B10.5b: keyed until the last mark's end plus the hang delay, unkeyed at that ms; the
        // space after the mark is inside the hang delay (spec, 21 Dec).
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
        let (_, e_us) = to_mark_end(&mut k, &mut tx, &mut rf, 10);
        let e = e_us.div_ceil(1000);
        k.tick(e + 199, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx), "one ms before the hang delay's end: keyed");
        k.on_high_priority(cwx(false, false), e + 199, &mut tx, &ctx(), &mut rf);
        assert!(k.tick(e + 200, 500, 300_000, &mut tx, &mut rf), "at its end: unkeyed");
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
    }

    /// Spec's reading of 21 Dec (emu's T-A3-51: 2061 ms, the hang counted from the space's end):
    /// the hang delay runs from the mark's key-off, so at 20 wpm (T 60 ms: dot 60, space 60) it
    /// ends a whole space before the old count; a hang shorter than the space ends the
    /// transmission in the space; a paddle pressed in the space keeps it.
    #[test]
    fn the_hang_delay_counts_from_the_mark_s_end_with_its_space_inside_it_t_a3_51() {
        for hang in [0u16, 30, 200, 2000] {
            let (mut tx, mut k, mut rf) = path();
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, hang));
            k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
            k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
            // The dot's mark from the key at 0: 60 ms at 20 wpm, weight 50 (B10.5a items 1-3).
            // The unkey resets the keyer, so with hang 0 its mark end is not seen after the tick.
            let mut t = 10;
            while k.keyed().is_some() {
                t += 1;
                k.on_high_priority(cwx(false, false), t, &mut tx, &ctx(), &mut rf);
                k.tick(t, 500, 300_000, &mut tx, &mut rf);
                if let Some(e) = k.cw.last_mark_end_us() {
                    assert_eq!(e, 60_000, "the dot's key-off");
                }
                assert!(t < 5000);
            }
            assert_eq!(t, 60 + hang as u64, "hang {hang}: unkeyed at the mark's end plus the hang, the 60 ms space inside it");
            assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        }
        // A dot pressed again in the space (hang 30 ms, shorter than the 60 ms space) keeps the
        // transmission: the next element follows.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 30));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
        let (t, _) = to_mark_end(&mut k, &mut tx, &mut rf, 10);
        k.on_high_priority(cwx(true, false), t + 5, &mut tx, &ctx(), &mut rf);
        for u in t + 5..t + 80 {
            k.tick(u, 500, 300_000, &mut tx, &mut rf);
            assert_eq!(k.keyed(), Some(Source::Cwx), "held in the space: keyed at {u}");
        }
    }

    #[test]
    fn break_in_ptt_and_cw_never_share_a_transmission() {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 300));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx));
        // PTT edge during the CW transmission: refused, not latched, the CW transmission goes on.
        k.on_high_priority(Requests { ptt: true, ..cwx(false, false) }, 100, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx));
        drive(&mut k, &mut tx, &mut rf, 100, 1000, |_| ptt(true));
        assert!(k.keyed().is_none(), "the held PTT bit never keys");
        // CWX paddle edge during a PTT transmission: refused, the keyer forms nothing.
        k.on_high_priority(ptt(false), 1000, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 1010, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        let n = rf.log.len();
        drive(&mut k, &mut tx, &mut rf, 1020, 1300, |_| Requests { ptt: true, ..cwx(true, false) });
        assert_eq!(rf.log.len(), n);
    }

    #[test]
    fn break_in_clear_elements_only_inside_ptt_after_a_new_edge() {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
        // Without PTT: nothing, not latched.
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        // PTT with the paddle already held: the transmission keys, no element until the paddle
        // is released and pressed again.
        drive(&mut k, &mut tx, &mut rf, 10, 300, |_| Requests { ptt: true, ..cwx(true, false) });
        assert_eq!(rf.log, ["key"]);
        assert_eq!(k.tx_state() >> 8 & 0xF, 1, "TX source PTT");
        drive(&mut k, &mut tx, &mut rf, 300, 320, |_| ptt(true));
        drive(&mut k, &mut tx, &mut rf, 320, 400, |_| Requests { ptt: true, ..cwx(true, false) });
        assert_eq!(rf.log, ["key", "on", "off"]);
        // PTT release ends the transmission and the keyer.
        k.on_high_priority(Requests { ptt: false, ..cwx(true, false) }, 400, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.log.last(), Some(&"unkey"));
        // CW not selected: a paddle edge in the PTT transmission forms no element.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(IAMBIC, 20, 0));
        drive(&mut k, &mut tx, &mut rf, 0, 50, |_| ptt(true));
        drive(&mut k, &mut tx, &mut rf, 50, 300, |_| Requests { ptt: true, ..cwx(true, false) });
        assert_eq!(rf.log, ["key"]);
    }

    #[test]
    fn cwx_cap_ends_the_cw_or_the_ptt_transmission_and_blocks() {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 100));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        let mut t = 0;
        while t < 1000 {
            t += 10;
            k.on_high_priority(cwx(true, false), t, &mut tx, &ctx(), &mut rf);
            assert!(!k.tick(t, 500, 300_000, &mut tx, &mut rf));
        }
        assert!(k.tick(1001, 500, 300_000, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::CwxCap as u32);
        // Dash pressed while dot still held: no key until both are 0.
        k.on_high_priority(cwx(true, true), 1010, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_high_priority(cwx(false, false), 1020, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(cwx(true, false), 1030, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx));
        // Break-in clear with CW selected: the cap ends the PTT transmission (B10.5b item 2.4).
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        drive(&mut k, &mut tx, &mut rf, 10, 1100, |_| Requests { ptt: true, ..cwx(true, false) });
        assert!(k.keyed().is_none());
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::CwxCap as u32);
    }

    #[test]
    fn duc_settings_while_keyed_wait_for_the_unkey_and_a_refusal_blocks_ptt() {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        k.on_duc_specific(&duc(BREAK_IN | CW, 20, 100));
        assert!(!k.duc().break_in, "deferred while keyed");
        assert!(!k.duc().cw_select, "bit [1] deferred too (T-B10-36 (4))");
        k.on_high_priority(ptt(false), 10, &mut tx, &ctx(), &mut rf);
        assert!(k.duc().break_in && k.duc().cw_select);
        // EER set: the next PTT edge is refused and not latched.
        k.on_duc_specific(&duc(0x01, 20, 0));
        k.on_high_priority(ptt(true), 20, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_duc_specific(&duc(0, 20, 0));
        k.on_high_priority(ptt(true), 30, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none(), "held PTT does not key after the refusal clears");
        // Speed 0: CWX does not key even with break-in.
        k.on_duc_specific(&duc(BREAK_IN, 0, 0));
        k.on_high_priority(cwx(true, false), 40, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        // Session end: back to the power-on settings; the clamp counter stays.
        k.on_duc_specific(&duc(BREAK_IN, 20, 5000));
        k.session_end();
        assert_eq!(*k.duc(), DucSettings::SESSION_START);
        assert_eq!(k.cw_hang_clamped, 1);
    }

    #[test]
    fn pa_enable_cleared_and_mode_class_change_unkey_and_never_rekey_t_b10_25() {
        let mut tx = armed();
        let mut k = KeyPath::new();
        k.set_closed_bands(0); // open, as the board sets it at start
        k.set_band_limits([u32::MAX; TX_RANGES.len()]); // no band limit: the board sets the real ones
        let mut rf = Rf::default();
        assert_eq!(k.tx_state() & 0x10, 0x10); // PA disabled until the host sets it
        k.pa_enable(true, &mut tx, &mut rf);
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.pa_enable(false, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::PaDisabled as u32);
        assert_eq!(tx.state(), crate::tx::ArmState::Armed, "T-B10-25: the arm kept");
        k.pa_enable(true, &mut tx, &mut rf);
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_high_priority(ptt(false), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 30, &mut tx, &ctx(), &mut rf);
        assert!(k.mode_class_changed(&mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::ModeClass as u32);
        assert_eq!(rf.log, ["key", "unkey", "key", "unkey"]);
    }

    #[test]
    fn a_takeover_by_a_high_priority_packet_alone_or_a_run_bit_restart_finds_the_session_start_duc_settings_t_a2_14() {
        // T-A2-14 (A3.6a; Table A3-4): A sets PA enable, CW select, break-in, hang delay 500 ms,
        // RF delay 20 ms, 20 wpm and EER, and a DUC0 rate and size that are not 192 and 24. B takes
        // over with a High Priority packet only, or A stops and starts again with a run bit only:
        // PA disabled (TX_STATE bit 4), the session-start DUC settings (format 192/24, no EER),
        // and once PA enable is set again a PTT edge keys (no EER refusal) and a held CWX paddle
        // forms no element (CW select and break-in cleared). KEY is not in v1.0 (0030).
        for takeover in [true, false] {
            let (mut tx, mut k, mut rf) = path();
            let mut p = duc(BREAK_IN | CW | IAMBIC | 0x01, 20, 500);
            p[13] = 20;
            p[14..16].copy_from_slice(&96u16.to_be_bytes());
            p[16] = 16;
            k.on_duc_specific(&p);
            let a = *k.duc();
            assert!(a.eer && a.cw_select && a.break_in && a.hang_ms == 500 && a.rf_delay_ms == 20 && a.speed_wpm == 20);
            assert!(!a.format_ok() && a.refused(), "A's settings in force");
            // B's takeover, or A's run bit cleared: either drops the arm (A3.2).
            let why = if takeover { crate::tx::DropReason::Takeover } else { crate::tx::DropReason::RunCleared };
            assert!(tx.drop(why, &mut rf));
            k.arm_dropped();
            k.session_end();
            assert_eq!(*k.duc(), DucSettings::SESSION_START, "takeover {takeover}");
            assert!(k.duc().format_ok() && !k.duc().refused(), "192/24, no EER (takeover {takeover})");
            assert_eq!(k.tx_state() & 0x10, 0x10, "PA disabled (takeover {takeover})");
            let mut tx = armed();
            k.pa_enable(true, &mut tx, &mut rf);
            let n = rf.log.len();
            drive(&mut k, &mut tx, &mut rf, 1_000, 1_300, |_| Requests { ptt: true, ..cwx(true, false) });
            assert_eq!(k.keyed(), Some(Source::Ptt), "no EER refusal stands (takeover {takeover})");
            assert_eq!(rf.log[n..], ["key"], "no element (takeover {takeover})");
        }
    }

    #[test]
    fn pa_enable_is_cleared_at_a_session_end_and_a_takeover_and_the_next_owner_must_set_it_t_a3_74() {
        // T-A3-74 (coverage audit; A3.6a, Table A3-4): after a session end, and after a
        // takeover, General byte 58 bit 0 reads cleared: the new owner's PTT edge keys nothing
        // until it sets PA enable again, and then only on a new 0->1 edge.
        for takeover in [false, true] {
            let (mut tx, mut k, mut rf) = path();
            assert!(k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf));
            if takeover {
                assert!(tx.drop(crate::tx::DropReason::Takeover, &mut rf), "a takeover drops the arm and unkeys");
                k.arm_dropped();
            } else {
                rf.unkey();
            }
            k.session_end();
            assert!(k.keyed().is_none());
            assert_eq!(k.tx_state() & 0x10, 0x10, "PA enable reads cleared (takeover {takeover})");
            // The next owner arms; its PTT edge with PA enable still clear keys nothing. The board
            // gives the key context PA enable from the session's General packet, which the end
            // and the takeover clear (session.rs) together with this one (p2.rs).
            let mut tx = armed();
            let no_pa = KeyContext { pa_enabled: false, ..ctx() };
            k.on_high_priority(ptt(false), 100, &mut tx, &no_pa, &mut rf);
            k.on_high_priority(ptt(true), 110, &mut tx, &no_pa, &mut rf);
            assert!(k.keyed().is_none(), "no key before PA enable is set again (takeover {takeover})");
            // Setting it asserts nothing; the held PTT does not key, a new edge does.
            k.pa_enable(true, &mut tx, &mut rf);
            assert!(k.keyed().is_none());
            k.on_high_priority(ptt(true), 120, &mut tx, &ctx(), &mut rf);
            assert!(k.keyed().is_none(), "a held PTT does not key after PA enable is set");
            k.on_high_priority(ptt(false), 130, &mut tx, &ctx(), &mut rf);
            assert!(k.on_high_priority(ptt(true), 140, &mut tx, &ctx(), &mut rf), "a new edge keys");
        }
    }

    #[test]
    fn the_path_refuses_a_key_while_its_own_pa_enable_is_clear_whatever_the_caller_says_b10_10() {
        // One source in the direction of a key: the caller's KeyContext.pa_enabled (the board's
        // General packet) and this path's TX_STATE bit 4 must both say enabled. With the path's
        // bit clear (power-on, pa_enable(false), a session end) PTT and CWX key nothing even
        // with a context that says enabled; nothing reaches the keyer.
        let mut tx = armed();
        let mut k = KeyPath::new();
        let mut rf = Rf::default();
        k.on_duc_specific(&duc(BREAK_IN | CW, 20, 200));
        assert_eq!(k.tx_state() & 0x10, 0x10, "clear at power-on");
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(false), 10, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(cwx(true, false), 20, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && rf.log.is_empty(), "no key with the path's bit clear: {:?}", rf.log);
        k.on_high_priority(cwx(false, false), 30, &mut tx, &ctx(), &mut rf);
        // Set, then cleared again: the same.
        k.pa_enable(true, &mut tx, &mut rf);
        k.pa_enable(false, &mut tx, &mut rf);
        k.on_high_priority(ptt(true), 40, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_high_priority(ptt(false), 50, &mut tx, &ctx(), &mut rf);
        // Both enabled: a new edge keys.
        k.pa_enable(true, &mut tx, &mut rf);
        assert!(k.on_high_priority(ptt(true), 60, &mut tx, &ctx(), &mut rf));
        // And the caller's word alone still refuses (the other direction).
        k.on_high_priority(ptt(false), 70, &mut tx, &ctx(), &mut rf);
        let no_pa = KeyContext { pa_enabled: false, ..ctx() };
        k.on_high_priority(ptt(true), 80, &mut tx, &no_pa, &mut rf);
        assert!(k.keyed().is_none());
    }

    #[test]
    fn the_host_s_i_q_counts_from_the_key_sequence_s_first_step_for_the_keyed_interval_db509927() {
        // spec db509927 (A3.9a item 4): the keyed interval beside a DUC stream starts at the key
        // sequence's first step. A PTT key whose sequence runs over several calls: duc_iq_in_use
        // (the underrun check, the crest factor) waits for the key; the sequence's form holds
        // from the request on, and both hold once keyed.
        let (mut tx, mut k, mut rf) = path();
        rf.pending = 3;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && k.keyed_or_keying(), "the sequence runs");
        assert!(!k.duc_iq_in_use(), "not keyed yet");
        assert!(k.duc_iq_in_use_from_the_sequence(), "the keyed interval from the first step");
        let mut t = 5;
        while k.keyed().is_none() && t < 100 {
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            assert!(k.keyed().is_some() || k.duc_iq_in_use_from_the_sequence(), "through the whole sequence ({t} ms)");
            t += 5;
        }
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert!(k.duc_iq_in_use() && k.duc_iq_in_use_from_the_sequence());
        // Released: neither.
        k.on_high_priority(ptt(false), t, &mut tx, &ctx(), &mut rf);
        k.tick(t + 1, 500, 300_000, &mut tx, &mut rf);
        assert!(!k.keyed_or_keying() && !k.duc_iq_in_use_from_the_sequence());
        // CW selected without break-in: the host's I&Q is not in use, keyed or keying.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(CW, 20, 200));
        assert!(k.duc().cw_select && !k.duc().break_in);
        rf.pending = 3;
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(!k.duc_iq_in_use_from_the_sequence());
        // A CWX key's sequence is not the host's I&Q.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        rf.pending = 3;
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed_or_keying() && !k.duc_iq_in_use_from_the_sequence());
    }

    #[test]
    fn underrun_unkeys_ptt_after_the_underrun_time_bounded_by_the_keyed_timeout() {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.duc_iq_in_use());
        // Underflow from 10 ms, underrun time 50 ms: not before 60, unkeyed at 61.
        assert!(!k.underrun(60, Some(10), 50, 500, &mut tx, &mut rf));
        assert!(k.underrun(61, Some(10), 50, 500, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Underrun as u32);
        assert_eq!(tx.state(), crate::tx::ArmState::Armed, "arm kept");
        // KEYED_TIMEOUT 100 ms bounds an underrun time above it.
        k.on_high_priority(ptt(false), 70, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 80, &mut tx, &ctx(), &mut rf);
        assert!(!k.underrun(180, Some(80), 300, 100, &mut tx, &mut rf));
        assert!(k.underrun(181, Some(80), 300, 100, &mut tx, &mut rf));
        // Break-in clear with CW selected: the keyer forms the RF, the check is waived.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(!k.duc_iq_in_use());
        assert!(!k.underrun(1000, Some(0), 50, 500, &mut tx, &mut rf));
        assert_eq!(k.keyed(), Some(Source::Ptt));
    }

    /// The phase word for a frequency (B3.8), rounded up so that it converts back exactly.
    fn word(hz: u64) -> u32 {
        ((hz << 32).div_ceil(DSP_CLOCK_HZ)) as u32
    }

    fn atu_path() -> (TxCore, KeyPath, Rf) {
        let m = Measured { atu: Some(crate::tx::AtuParams { time_limit_ms: 1000 }), ..measured() };
        let mut tx = TxCore::new(1, &m);
        let v = tx.token() ^ ARM_MAGIC;
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Armed);
        let mut k = KeyPath::new();
        k.set_closed_bands(0); // open, as the board sets it at start
        k.set_band_limits([u32::MAX; TX_RANGES.len()]); // no band limit: the board sets the real ones
        let mut rf = Rf::default();
        k.pa_enable(true, &mut tx, &mut rf);
        (tx, k, rf)
    }

    /// 0127: after an `RF_PATH_TEST` wrote the ATU latches (no safe value is known to restore),
    /// every arm gets `NOT_CALIBRATED` and `ATU_STATE` reads 5 until the next start, even with a
    /// complete calibration set with P-ATU-1 and with the measurement flag.
    #[cfg(feature = "measurement")]
    #[test]
    fn after_the_atu_latches_are_written_every_arm_is_not_calibrated_and_atu_state_is_5_0127() {
        let m = Measured { atu: Some(crate::tx::AtuParams { time_limit_ms: 1000 }), ..measured() };
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        let k = KeyPath::new();
        // Before: the set arms and ATU_STATE is the key path's own.
        let mut tx = TxCore::new(1, &m);
        assert_ne!(k.atu_state(&tx), ATU_UNKNOWN as u32);
        tx.atu_latches_written();
        assert!(tx.atu_latches_dirty());
        assert_eq!(k.atu_state(&tx), ATU_UNKNOWN as u32, "ATU_STATE 5");
        let v = tx.token() ^ ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
        // The measurement flag's provisional values do not lift it.
        tx.set_measurement(true);
        let v = tx.token() ^ ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
        assert_eq!(tx.state(), ArmState::Disarmed);
        // The next start (a new core: RAM only) arms again.
        let mut tx = TxCore::new(2, &m);
        assert!(!tx.atu_latches_dirty());
        let v = tx.token() ^ ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Armed);
    }

    #[test]
    fn t_b10_47_unkey_reasons_at_the_end_of_an_atu_cycle() {
        let reason = |k: &KeyPath| k.tx_state() >> 16;
        let (mut tx, mut k, mut rf) = atu_path();
        // Tuned by itself: reason 11, ATU_STATE 3.
        k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf).unwrap();
        rf.atu = Some(true);
        k.tick(10, 500, 300_000, &mut tx, &mut rf);
        assert_eq!((reason(&k), k.atu_state(&tx)), (11, 3));
        // Failed by itself: reason 11, ATU_STATE 4.
        k.on_high_priority(ptt(false), 3000, &mut tx, &ctx(), &mut rf);
        k.atu_tune(1, 3000, &mut tx, &ctx(), &mut rf).unwrap();
        rf.atu = Some(false);
        k.tick(3010, 500, 300_000, &mut tx, &mut rf);
        assert_eq!((reason(&k), k.atu_state(&tx)), (11, 4));
        // Aborted by ATU_TUNE = 0 (on level 1 the stop request of item 1): reason 1, 4.
        k.atu_tune(1, 6000, &mut tx, &ctx(), &mut rf).unwrap();
        k.atu_tune(0, 6010, &mut tx, &ctx(), &mut rf).unwrap();
        assert_eq!((reason(&k), k.atu_state(&tx)), (1, 4));
        // The tune time: reason 4, limit id 8, ATU_STATE 4.
        k.on_high_priority(ptt(false), 9000, &mut tx, &ctx(), &mut rf);
        k.atu_tune(1, 9000, &mut tx, &ctx(), &mut rf).unwrap();
        k.on_high_priority(ptt(false), 9900, &mut tx, &ctx(), &mut rf);
        k.tick(10_001, 500, 300_000, &mut tx, &mut rf);
        assert_eq!((reason(&k), k.atu_state(&tx)), ((LIMIT_ATU_TIME_ID as u32) << 8 | 4, 4));
    }

    #[test]
    fn atu_tune_answer_order_and_the_closed_lock() {
        // This build: 1 is NOT_CALIBRATED, ATU_STATE 5; 0 is accepted and does nothing.
        let mut tx = TxCore::new(1, &MEASURED);
        let mut k = KeyPath::new();
        k.set_closed_bands(0); // open, as the board sets it at start
        k.set_band_limits([u32::MAX; TX_RANGES.len()]); // no band limit: the board sets the real ones
        let mut rf = Rf::default();
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Err(WriteReject::NotCalibrated));
        assert_eq!(k.atu_tune(0, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Nothing));
        assert_eq!(k.atu_tune(2, 0, &mut tx, &ctx(), &mut rf), Err(WriteReject::BadValue));
        assert_eq!(k.atu_state(&tx), 5);
        assert!(rf.log.is_empty());
        // With the ATU parameters but not armed: NOT_ARMED.
        let m = Measured { atu: Some(crate::tx::AtuParams { time_limit_ms: 1000 }), ..measured() };
        let mut tx = TxCore::new(1, &m);
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Err(WriteReject::NotArmed));
        assert_eq!(k.atu_state(&tx), 0);
        // Keyed by PTT: KEYED; another key condition failing: NOT_KEYABLE.
        let (mut tx, mut k, mut rf) = atu_path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
        k.on_high_priority(ptt(false), 20, &mut tx, &ctx(), &mut rf);
        let out = KeyContext { freq_in_range: false, ..ctx() };
        assert_eq!(k.atu_tune(1, 30, &mut tx, &out, &mut rf), Err(WriteReject::NotKeyable));
    }

    #[test]
    fn atu_cycle_owns_the_key_ends_unkeyed_and_repeats_are_no_ops() {
        let (mut tx, mut k, mut rf) = atu_path();
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!((k.atu_state(&tx), k.tx_state() & 0xF01, k.atu_tune_in_force()), (2, 0x401, 1));
        // A PTT edge neither keys nor ends the tune; a repeated start is a no-op.
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Atu));
        assert_eq!(k.atu_tune(1, 20, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::NoOp));
        // The tuner reports tuned: unkeyed, ATU_STATE 3; the held PTT does not key.
        rf.atu = Some(true);
        assert!(k.tick(100, 500, 300_000, &mut tx, &mut rf));
        assert_eq!((k.keyed(), k.atu_state(&tx)), (None, 3));
        k.on_high_priority(ptt(true), 110, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        k.on_high_priority(ptt(false), 120, &mut tx, &ctx(), &mut rf);
        // Within 2 s of the end: no-op; after it a new cycle; 0 aborts it: ATU_STATE 4.
        assert_eq!(k.atu_tune(1, 2099, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::NoOp));
        assert_eq!(k.atu_tune(1, 2100, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!(k.atu_tune(0, 2200, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
        assert_eq!((k.keyed(), k.atu_state(&tx)), (None, 4));
        // The tune time: unkey, reason 4 with LIMIT_ATU_TIME, failed.
        assert_eq!(k.atu_tune(1, 4300, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        let mut t = 4300;
        while t < 5300 {
            t += 50;
            k.on_high_priority(ptt(false), t, &mut tx, &ctx(), &mut rf);
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
        }
        assert!(k.keyed().is_some());
        k.tick(5301, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.tx_state() >> 16, (LIMIT_ATU_TIME_ID as u32) << 8 | UnkeyReason::Limit as u32);
        assert_eq!(k.atu_state(&tx), 4);
        // The keyed timeout ends a tune as failed; ATU_STATE stays over a session end.
        assert_eq!(k.atu_tune(1, 7400, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert!(k.tick(7901, 500, 300_000, &mut tx, &mut rf));
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::KeyedTimeout as u32);
        k.session_end();
        assert_eq!(k.atu_state(&tx), 4);
        assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), rf.log.iter().filter(|e| **e == "unkey").count());
    }

    #[test]
    fn limit_status_shows_the_trips_since_the_last_request_and_trip_count_counts_them() {
        let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
        let (mut tx, mut k, mut rf) = path();
        // An unkey by a non-limit reason is no trip.
        k.on_high_priority(hp(14_100_000, true), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(14_100_000, false), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.limit_status(), k.trips), (0, 0));
        // LIMIT_TX_FREQ trips (bit 16 + 1).
        k.on_high_priority(hp(14_100_000, true), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(14_400_000, true), 30, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.limit_status(), k.trips), (1 << 17, 1));
        // It stays over the session end until the next TX request, and the count stays.
        k.session_end();
        k.pa_enable(true, &mut tx, &mut rf);
        assert_eq!(k.limit_status(), 1 << 17);
        k.on_high_priority(hp(14_100_000, true), 40, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.limit_status(), k.trips), (0, 1));
        // LIMIT_TX_TIME (bit 16 + 7).
        k.tick(40 + 60_001, 500_000, 60_000, &mut tx, &mut rf);
        assert_eq!((k.limit_status(), k.trips), (1 << 23, 2));
    }

    #[test]
    fn a_frequency_encoding_mismatch_refuses_and_does_not_latch() {
        let (mut tx, mut k, mut rf) = path();
        let bad = KeyContext { encoding_mismatch: true, ..ctx() };
        k.on_high_priority(ptt(true), 0, &mut tx, &bad, &mut rf);
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && rf.log.is_empty());
    }

    #[test]
    fn the_ranges_follow_the_configured_region_c_6() {
        // T-A1-65: region 0, each edge of every range inside, 1 Hz outside each edge outside.
        for &(lo, hi) in tx_ranges(0) {
            assert!(tx_state_in(0, lo as u64).is_some() && tx_state_in(0, hi as u64).is_some());
            assert!(tx_state_in(0, lo as u64 - 1).is_none() && tx_state_in(0, hi as u64 + 1).is_none());
        }
        // Another region has no range in this version: nothing is in range.
        assert!(tx_ranges(1).is_empty() && tx_state_in(1, 14_100_000).is_none());
        let (mut tx, mut k, mut rf) = path();
        let hp = Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() };
        k.on_high_priority(hp, 0, &mut tx, &ctx(), &mut rf);
        assert!(k.tx_in_range());
        k.on_high_priority(Requests { ptt: false, ..hp }, 10, &mut tx, &ctx(), &mut rf);
        k.set_region(1);
        assert!(!k.tx_in_range());
        k.session_end();
        k.on_high_priority(Requests { ptt: false, ..hp }, 20, &mut tx, &ctx(), &mut rf);
        assert!(!k.tx_in_range(), "the region is configuration, not session state");
    }

    #[test]
    fn phase_words_and_ranges() {
        for hz in [1_800_000u64, 7_100_000, 14_350_000, 54_000_000] {
            assert_eq!(phase_to_hz(word(hz)), hz);
        }
        assert_eq!(tx_state_of(1_800_000), Some(0));
        assert_eq!(tx_state_of(2_000_000), Some(0));
        assert_eq!(tx_state_of(2_000_001), None);
        assert_eq!(tx_state_of(14_200_000), Some(4));
        assert_eq!(tx_state_of(0), None);
    }

    #[test]
    fn a_retune_while_keyed_is_followed_in_its_state_and_unkeys_otherwise_a3_9() {
        let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(hp(14_100_000, true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // Same range (same state until the filter plan, P-RF-1): followed, no unkey.
        k.on_high_priority(hp(14_300_000, true), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // Another range: unkey reason 6 before it applies; the held PTT does not key again.
        k.on_high_priority(hp(21_200_000, true), 20, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        assert_eq!(k.tx_state() >> 16, UnkeyReason::Retune as u32);
        assert!(k.tx_in_range());
        k.on_high_priority(hp(21_200_000, false), 30, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(21_200_000, true), 40, &mut tx, &ctx(), &mut rf);
        // Outside every range: reason 4 with LIMIT_TX_FREQ, arm kept.
        k.on_high_priority(hp(21_500_000, true), 50, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.tx_state() >> 16, (LIMIT_TX_FREQ_ID as u32) << 8 | UnkeyReason::Limit as u32);
        assert!(!k.tx_in_range());
        assert_eq!(tx.state(), crate::tx::ArmState::Armed);
        // The same with a CW transmission in its hang delay.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 500));
        let cw = |hz: u64, dot: bool| Requests { duc0: Some(word(hz)), ..cwx(dot, false) };
        k.on_high_priority(cw(7_050_000, true), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(cw(7_050_000, false), 10, &mut tx, &ctx(), &mut rf);
        k.tick(200, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx), "in the hang delay");
        k.on_high_priority(cw(10_120_000, false), 210, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none());
        assert_eq!(k.tx_state() >> 16, UnkeyReason::Retune as u32);
    }

    #[test]
    fn requests_parse() {
        let mut p = [0u8; 1444];
        p[4] = 0x03;
        p[5] = 0x06; // paddles without bit 0: ignored
        assert_eq!(Requests::parse(&p), Requests { ptt: true, cwx: false, dot: false, dash: false, duc0: Some(0), seq: 0, drive: Some(0) });
        p[329..333].copy_from_slice(&word(7_100_000).to_be_bytes());
        assert_eq!(Requests::parse(&p).duc0.map(phase_to_hz), Some(7_100_000));
        assert_eq!(Requests::parse(&p[..300]).duc0, None);
        p[5] = 0x07;
        assert!(Requests::parse(&p).cwx_request());
    }

    /// A numbered PTT packet.
    fn nptt(seq: u32, on: bool) -> Requests {
        Requests { ptt: on, seq, ..Default::default() }
    }

    #[test]
    fn b11_6a_a_stale_release_unkeys_with_reason_1_arm_kept_and_never_rekeys_t_b11_16() {
        let (mut tx, mut k, mut rf) = path();
        for n in 1..=3 {
            k.on_high_priority(nptt(n, false), n as u64, &mut tx, &ctx(), &mut rf);
        }
        assert!(k.order.numbered());
        k.on_high_priority(nptt(4, true), 100, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        k.on_high_priority(nptt(6, true), 110, &mut tx, &ctx(), &mut rf);
        // An older packet with PTT 0: discarded, but it unkeys (reason 1); the arm stays.
        assert!(k.on_high_priority(nptt(5, false), 120, &mut tx, &ctx(), &mut rf));
        assert_eq!(k.keyed(), None);
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        assert_ne!(tx.state(), crate::tx::ArmState::Disarmed, "arm kept");
        assert_eq!((k.order.release, k.order.stale), (1, 1));
        // Later accepted packets with PTT 1 do not key; an accepted 0 then 1 keys.
        k.on_high_priority(nptt(7, true), 130, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        k.on_high_priority(nptt(8, false), 140, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(nptt(9, true), 150, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert_eq!(rf.log, ["key", "unkey", "key"]);
    }

    #[test]
    fn b11_6a_discarded_packets_have_no_effect_and_the_keyed_timeout_runs_on_t_b11_10() {
        let (mut tx, mut k, mut rf) = path();
        for n in 1..=3 {
            k.on_high_priority(nptt(n, false), n as u64, &mut tx, &ctx(), &mut rf);
        }
        // A newer PTT 0, then an older PTT 1: discarded, counted, no key.
        k.on_high_priority(nptt(5, false), 1_000, &mut tx, &ctx(), &mut rf);
        assert!(!k.on_high_priority(nptt(4, true), 1_001, &mut tx, &ctx(), &mut rf));
        assert_eq!((k.keyed(), k.order.stale), (None, 1));
        // Keyed, then only duplicates with PTT 1 (four, fewer than the five that resynchronise):
        // the keyed timeout counts from the last accepted packet and unkeys (reason 2).
        k.on_high_priority(nptt(6, true), 2_000, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        for t in 2_001..2_300u64 {
            if t % 60 == 0 {
                k.on_high_priority(nptt(6, true), t, &mut tx, &ctx(), &mut rf);
            }
            k.tick(t, 250, 300_000, &mut tx, &mut rf);
        }
        assert_eq!(k.order.stale, 1 + 4);
        assert_eq!(k.keyed(), None, "duplicates do not hold the transmission");
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::KeyedTimeout as u32);
    }

    #[test]
    fn b11_6a_unnumbered_edges_need_10_ms_from_the_latest_1_and_a_session_restarts_unnumbered() {
        let (mut tx, mut k, mut rf) = path();
        k.arm_confirmed(0);
        k.on_high_priority(ptt(true), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(false), 25, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 28, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "8 ms after the 1 at 20: ignored, not latched");
        k.on_high_priority(ptt(true), 40, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "the bit counts as 1: no edge");
        k.on_high_priority(ptt(false), 41, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 50, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "10 ms after the 1 at 40");
        // A session end restarts the filter (unnumbered) and keeps its counters.
        k.order.stale = 7;
        k.session_end();
        assert!(!k.order.numbered());
        assert_eq!(k.order.stale, 7);
    }

    #[test]
    fn the_b11_6a_vector_through_the_key_path_keys_at_20_42_60_and_unkeys_at_25_45_t_b11_13() {
        // The whole vector of B11.6a, unnumbered, armed at 0 ms: the keys at 20, 42 and 60, the
        // unkeys at 25 and 45 (released), the 1s at 28 and 50 ignored, no edge at 30.
        let (mut tx, mut k, mut rf) = path();
        k.arm_confirmed(0);
        let vector = [(20, true, true), (25, false, false), (28, true, false), (30, true, false), (40, false, false), (42, true, true), (45, false, false), (50, true, false), (55, false, false), (60, true, true)];
        for (t, on, keyed) in vector {
            k.on_high_priority(ptt(on), t, &mut tx, &ctx(), &mut rf);
            assert_eq!(k.keyed(), keyed.then_some(Source::Ptt), "at {t} ms");
            if t == 25 || t == 45 {
                assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32, "the unkey at {t} ms");
            }
        }
        assert_eq!(rf.log, ["key", "unkey", "key", "unkey", "key"]);
    }

    /// Step a key path every ms from `from` to `to`, packets every 10 ms while `packets(t)`;
    /// returns the time at which it unkeyed, if it did.
    #[allow(clippy::too_many_arguments)] // a test helper: the path, its time span and its inputs
    fn unkey_time(k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, from: u64, to: u64, keyed_timeout: u32, r: impl Fn(u64) -> Requests, packets: impl Fn(u64) -> bool) -> Option<u64> {
        for t in from..to {
            if t % 10 == 0 && packets(t) {
                k.on_high_priority(r(t), t, tx, &ctx(), rf);
            }
            k.tick(t, keyed_timeout, 300_000, tx, rf);
            if k.keyed().is_none() {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn t_a3_51_the_hang_delay_is_clamped_to_2000_ms_and_ends_by_the_keyed_timeout() {
        // 5000 ms written: 2000 ms in force, counted (GET_STATS cw_hang_clamped; the board logs
        // the clamp).
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 5000));
        assert_eq!((k.cw_hang_clamped, k.cw_hang_last), (1, 5000), "counted; the value kept for the log entry");
        // One dot at 20 wpm (60 ms and its space), packets going on: the hang delay is 2000 ms,
        // not 5000 (released after it, reason 1).
        let end = unkey_time(&mut k, &mut tx, &mut rf, 0, 6_000, 5_000, |t| cwx(t < 20, false), |_| true).expect("unkeyed");
        assert!((2_000..2_300).contains(&end), "hang delay of 2000 ms: unkeyed at {end}");
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Released as u32);
        // Packets stop during the hang delay (the last at 40 ms): the hang delay ends between
        // KEYED_TIMEOUT and KEYED_TIMEOUT + 10 ms after the last packet, reason 2.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 5000));
        let end = unkey_time(&mut k, &mut tx, &mut rf, 0, 6_000, 500, |t| cwx(t < 20, false), |t| t <= 40).expect("unkeyed");
        assert!((540..=550).contains(&end), "unkeyed at {end}, last packet at 40, KEYED_TIMEOUT 500");
        assert_eq!(k.tx_state() >> 16 & 0xFF, UnkeyReason::KeyedTimeout as u32);
        // RF is gone before the unkey (the keyer's element off first); SEND and the T/R relay
        // follow the unkey on the board (A3.9a).
        assert_eq!(rf.log, ["key", "on", "off", "unkey"]);
        assert_ne!(tx.state(), crate::tx::ArmState::Disarmed, "arm kept");
    }

    use crate::limits::{RfNotKeyed, Sample, SwrLimits, TempLimits, Thresholds};

    /// Gate's C (1) and (4) on emu's f82g, spec T-A3-84 (e): with a row in force, a reading that
    /// fails (ADC1 failed: every input missing) ends the key in the sample that sees it, the tick
    /// that failed (unkey reason 4, limit id SENSOR), so the bound is that tick's period (2 ms)
    /// plus the unkey, well inside Table A3-2's 10 ms; LIMIT_STATUS bit 16 + 9 from that sample;
    /// no fault (no sensor P-SEN-2 lists here); the next key refused while it lasts.
    #[test]
    fn a_failed_reading_ends_the_key_in_its_own_sample_and_refuses_the_next_f82g() {
        use crate::limits::missing;
        let swr = SwrLimits { s1_x1000: 2000, s2_x1000: 3000, p_min_mw: 1_000, p_swr_mw: 50_000 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
        k.on_high_priority(ptt(true), 1_000, &mut tx, &ctx(), &mut rf);
        k.tick(1_001, 500, 300_000, &mut tx, &mut rf);
        assert!(k.keyed().is_some());
        let ok = Sample { now_ms: 1_002, fwd_mw: Some(10_000), rev_mw: Some(0), ..Default::default() };
        assert_eq!(k.on_sample(ok, false, &mut tx, &mut rf).fault, None);
        assert!(k.keyed().is_some(), "judged and passed: keyed on");
        // The tick at 1_004 fails its reading (convert_all marks ADC1 failed in that tick).
        let failed = |t: u64| Sample { now_ms: t, missing: missing::ALL, ..Default::default() };
        let r = k.on_sample(failed(1_004), false, &mut tx, &mut rf);
        assert_eq!(r.fault, None, "no fault: no sensor P-SEN-2 lists (T-A3-84 (e))");
        assert!(k.keyed().is_none(), "unkeyed in the sample that failed: 0 ms after the failing tick");
        assert_eq!(k.tx_state() >> 16, (crate::limits::id::SENSOR as u32) << 8 | UnkeyReason::Limit as u32);
        let sensor_trip = 1u32 << (16 + crate::limits::id::SENSOR as u32);
        assert_ne!(k.limit_status() & sensor_trip, 0, "LIMIT_STATUS bit 25 from the failing sample");
        assert_ne!(k.limit_status() & (1 << (16 + crate::limits::id::SWR as u32)), 0, "and bit 18, the SWR row that could not be judged");
        // The next key is refused while the reading stays failed, at every sample (a new request
        // clears LIMIT_STATUS's trips, as at every request: Limits::new_request).
        for t in [1_010u64, 1_020, 1_030] {
            assert_eq!(k.on_sample(failed(t), false, &mut tx, &mut rf).fault, None);
            k.on_high_priority(ptt(false), t + 1, &mut tx, &ctx(), &mut rf);
            k.on_high_priority(ptt(true), t + 2, &mut tx, &ctx(), &mut rf);
            k.tick(t + 3, 500, 300_000, &mut tx, &mut rf);
            assert!(k.keyed().is_none(), "a key refused at {t} while the reading has failed");
        }
    }

    fn with_limits(th: Thresholds) -> (TxCore, KeyPath, Rf) {
        let (tx, mut k, rf) = path();
        k.limits = crate::limits::Limits::new(th);
        (tx, k, rf)
    }

    /// emu's T-A3-11 break-in case on 0b86cc4f (gate's item 7): a CWX key that lands at the end of
    /// its key sequence (poll_key_wait, in tick_key after the tick), the press held, the forward
    /// power visible from the RF step. The mark, and so "RF commanded", starts in the pass that
    /// keys, so that pass's sample is no RF while not keyed. Before: element_on stayed false until
    /// the next run_keyer, and FAULT 10 came 0.8 ms after the RF step.
    #[test]
    fn a_cwx_key_landing_at_its_sequence_s_end_commands_rf_in_that_pass_no_false_rf_not_keyed_t_a3_11() {
        for iambic in [false, true] {
            let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 5, min_gap_ms: 0 };
            let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
            rf.timer = Some(crate::cw_timer::CwShared::new());
            k.on_duc_specific(&duc(BREAK_IN | if iambic { IAMBIC } else { 0 }, 20, 200));
            rf.pending = 3;
            k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
            for t in [5, 15] {
                k.poll_relays(t, &mut tx, &ctx(), &mut rf);
                k.on_high_priority(cwx(true, false), t, &mut tx, &ctx(), &mut rf);
            }
            // The pass that keys: the tick first (no source yet), then the key, then the sample.
            k.tick(21, 500, 300_000, &mut tx, &mut rf);
            assert!(k.poll_relays(21, &mut tx, &ctx(), &mut rf), "keyed at 21 ms ({iambic})");
            assert!(rf.timer.as_ref().is_some_and(|c| c.out()), "the mark on in the pass that keys ({iambic})");
            let s = Sample { now_ms: 21, fwd_mw: Some(50_000), ..Default::default() };
            assert_eq!(k.on_sample(s, false, &mut tx, &mut rf).fault, None, "the RF step's forward power is commanded RF ({iambic})");
            assert_eq!(k.keyed(), Some(Source::Cwx));
        }
    }

    /// One keyer-fed transmission with one 60 ms dot (its RF off at the timer's edge),
    /// the key path ticked every `period` ms from `phase`: then a reading `after` ms past that
    /// edge. Returns the fault, if any. `ptt`: PTT the keyer feeds (CW selected, break-in clear),
    /// else CWX with break-in.
    fn after_dot(period: u64, phase: u64, after: u64, ptt_fed: bool) -> Option<u8> {
        let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 5, min_gap_ms: 0 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
        rf.timer = Some(crate::cw_timer::CwShared::new());
        let press = |on: bool| if ptt_fed { Requests { ptt: true, ..cwx(on, false) } } else { cwx(on, false) };
        k.on_duc_specific(&duc(if ptt_fed { CW | IAMBIC } else { BREAK_IN | IAMBIC }, 20, 500));
        // PTT the keyer feeds: PTT first, the paddle 1 ms later (cwx_ready), so the dot is 1 to 61.
        let start = if ptt_fed {
            k.on_high_priority(Requests { ptt: true, ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
            1
        } else {
            0
        };
        k.on_high_priority(press(true), start, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(press(false), start + 10, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_some());
        let edge = start + 60;
        let mut t = start + 1 + phase;
        while t < edge + after {
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
            t += period;
        }
        assert_eq!(k.cw.last_mark_end_us(), Some(edge * 1000), "the dot's RF off at the timer's edge");
        let s = Sample { now_ms: edge + after, fwd_mw: Some(50_000), ..Default::default() };
        k.on_sample(s, false, &mut tx, &mut rf).fault
    }

    /// Gate's item 7, the other edge: after a CW element's RF off (the keyer timer's edge,
    /// between ticks), t_blank counts from that edge, not from the tick that next reads the
    /// mirror. A reading t_blank + 1 ms after the edge is RF while not keyed at every tick period
    /// (2 ms, and the longer gaps of a loaded pass) and phase; one at t_blank - 1 ms is not.
    /// Before, t_blank ran from the tick, up to a period later, and hid it.
    #[test]
    fn after_a_cwx_element_t_blank_counts_from_its_rf_off_at_the_timer_s_edge_at_every_tick_phase_a3_9a_item_6() {
        for period in 2..=4u64 {
            for phase in 0..period {
                assert_eq!(after_dot(period, phase, 5 - 1, false), None, "within t_blank of the edge ({period} ms, phase {phase})");
                assert_eq!(after_dot(period, phase, 5 + 1, false), Some(crate::fault::code::RF_NOT_KEYED), "t_blank + 1 ms after the edge ({period} ms, phase {phase})");
            }
        }
    }

    /// Gate's item 7, "commanded" follows the element's RF off with no masking gap beyond the
    /// detection time, for the other keyer-fed transmission: PTT with CW selected and break-in
    /// clear (keyer_feeds; B10.5b item 2.3), the same rule at every tick period and phase.
    #[test]
    fn a_ptt_transmission_the_keyer_feeds_blanks_from_each_element_s_rf_off_not_from_a_later_tick_a3_9a_item_6() {
        for period in 2..=4u64 {
            for phase in 0..period {
                assert_eq!(after_dot(period, phase, 5 - 1, true), None, "within t_blank of the edge ({period} ms, phase {phase})");
                assert_eq!(after_dot(period, phase, 5 + 1, true), Some(crate::fault::code::RF_NOT_KEYED), "t_blank + 1 ms after the edge ({period} ms, phase {phase})");
            }
        }
    }

    #[test]
    fn wired_limits_with_pending_thresholds_never_act() {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        let s = Sample { fwd_mw: Some(500_000), rev_mw: Some(500_000), pa_temp_mc: Some(200_000), supply_mv: Some(30_000), current_ma: Some(99_000), ..Default::default() };
        for t in 1..1_000 {
            let r = k.on_sample(Sample { now_ms: t, ..s }, false, &mut tx, &mut rf);
            assert_eq!(r, SampleResult::default());
        }
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert_eq!((k.trips, k.limit_status(), k.limit_inhibit(), k.tx_state() & 0b10_0110), (0, 0, 0, 0));
    }

    #[test]
    fn wired_swr_above_s2_unkeys_with_reason_4_and_limit_id_2_and_counts() {
        let swr = SwrLimits { s1_x1000: 2000, s2_x1000: 3000, p_min_mw: 1_000, p_swr_mw: 20_000 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        let r = k.on_sample(Sample { now_ms: 1, fwd_mw: Some(50_000), rev_mw: Some(50_000), ..Default::default() }, false, &mut tx, &mut rf);
        assert!(r.changed && r.fault.is_none());
        assert_eq!(k.keyed(), None);
        assert_eq!(k.tx_state() >> 16, (crate::limits::id::SWR as u32) << 8 | UnkeyReason::Limit as u32);
        assert_eq!((k.trips, k.limit_status() >> 16), (1, 1 << crate::limits::id::SWR));
        assert_ne!(tx.state(), crate::tx::ArmState::Disarmed, "UNKEY keeps the arm");
        // Between S1 and S2 on the next transmission: capped, REDUCE in TX_STATE bit 2.
        k.on_high_priority(ptt(false), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 40, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.limit_status() >> 16, 0, "a new request clears the tripped bits");
        // 7 W reflected of 50 W: SWR 2.19, between S1 and S2.
        let r = k.on_sample(Sample { now_ms: 41, fwd_mw: Some(50_000), rev_mw: Some(7_000), ..Default::default() }, false, &mut tx, &mut rf);
        assert_eq!((r.cap_mw, k.keyed().is_some(), k.tx_state() & 0b100), (Some(20_000), true, 0b100));
    }

    #[test]
    fn wired_inhibit_refuses_the_key_not_latched_and_t4_is_handed_to_the_fault_path_t_a3_16_t_a3_31() {
        let th = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { pa_temp: Some(th), ..Thresholds::PENDING });
        let hot = |t, c| Sample { now_ms: t, pa_temp_mc: Some(c), ..Default::default() };
        // At T3 while unkeyed: the inhibit stands; a PTT edge does not key and is not latched.
        k.on_sample(hot(0, 81_000), false, &mut tx, &mut rf);
        assert_eq!((k.limit_inhibit(), k.tx_state() & 0b10_0000), (1 << crate::limits::id::PA_TEMP, 0b10_0000));
        k.on_high_priority(ptt(true), 100, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        // The inhibit lifts below T3 - hysteresis: the held PTT does not key; a new edge does.
        k.on_sample(hot(200, 74_000), false, &mut tx, &mut rf);
        assert_eq!(k.limit_inhibit(), 0);
        k.on_high_priority(ptt(true), 210, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "held bit: not latched");
        k.on_high_priority(ptt(false), 220, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), 240, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "a new edge keys");
        // T4 while keyed: the fault goes to the caller (the arm drops with reason 6 there), and
        // the key path does not unkey with the limit id (Table A3-1).
        let r = k.on_sample(hot(300, 95_000), false, &mut tx, &mut rf);
        assert_eq!(r.fault, Some(crate::fault::code::PA_OVERTEMP));
        assert_ne!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Limit as u32, "no 0x40 + id path");
        assert!(!k.pa_overtemp_gone());
    }

    #[test]
    fn wired_rf_not_keyed_runs_in_a_cw_element_gap() {
        let th = Thresholds { rf_not_keyed: Some(RfNotKeyed { threshold_mw: 100, t_blank_ms: 5, min_gap_ms: 0 }), ..Thresholds::PENDING };
        let (mut tx, mut k, mut rf) = with_limits(th);
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        // During the mark RF is commanded: no fault however strong.
        let r = k.on_sample(Sample { now_ms: 10, fwd_mw: Some(50_000), ..Default::default() }, false, &mut tx, &mut rf);
        assert_eq!(r.fault, None);
        // Run into the gap after the dot (paddle released), then RF above the threshold.
        drive(&mut k, &mut tx, &mut rf, 1, 100, |t| cwx(t < 20, false));
        assert!(k.keyed().is_some(), "in the hang delay");
        let r = k.on_sample(Sample { now_ms: 101, fwd_mw: Some(200), ..Default::default() }, false, &mut tx, &mut rf);
        assert_eq!(r.fault, Some(crate::fault::code::RF_NOT_KEYED));
    }

    #[test]
    fn wired_rf_not_keyed_runs_in_a_ptt_i_and_q_silence_longer_than_t_blank_t_a3_57() {
        let th = Thresholds { rf_not_keyed: Some(RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 }), ..Thresholds::PENDING };
        let (mut tx, mut k, mut rf) = with_limits(th);
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        let s = |t| Sample { now_ms: t, fwd_mw: Some(5_000), ..Default::default() };
        // Non-zero samples up to 100 ms: commanded, no fault at any power.
        for t in 1..=100 {
            assert_eq!(k.on_sample(s(t), false, &mut tx, &mut rf).fault, None);
        }
        // Zeros from then on (host CW as I&Q, PTT still set): RF that has not decayed after
        // t_blank is a fault; within t_blank it is not.
        assert_eq!(k.on_sample(s(119), true, &mut tx, &mut rf).fault, None, "19 ms: blanked");
        assert_eq!(k.on_sample(s(120), true, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "20 ms");
        // RF that decays within t_blank: no fault.
        let (mut tx, mut k, mut rf) = with_limits(th);
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        k.on_sample(s(50), false, &mut tx, &mut rf);
        k.on_sample(Sample { now_ms: 60, fwd_mw: Some(5_000), ..Default::default() }, true, &mut tx, &mut rf);
        assert_eq!(k.on_sample(Sample { now_ms: 75, fwd_mw: Some(50), ..Default::default() }, true, &mut tx, &mut rf).fault, None, "decayed below the threshold");
    }

    /// Relays on simulated P-RF-2/3 (t_settle 10 ms, guard t_rf_off 5 ms), at a receive state.
    fn relays() -> crate::relays::Relays {
        let t = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 5_000 } };
        crate::relays::Relays::new(t, crate::relays::PathState::Rx(0))
    }

    #[test]
    fn with_relays_an_edge_waits_t_settle_then_keys_while_still_held_m4_step_3() {
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
        // The edge needs the 14 MHz TX state: the relays switch, the edge waits (no key yet).
        k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)));
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
        assert!(!k.poll_relays(9, &mut tx, &ctx(), &mut rf));
        assert_eq!(k.keyed(), None, "1 ms before t_settle");
        assert!(k.poll_relays(10, &mut tx, &ctx(), &mut rf));
        assert_eq!((k.keyed(), k.relay_wait()), (Some(Source::Ptt), None), "keyed at t_settle");
        // The same state next time, after RF gone and still settled: keys at once.
        k.on_high_priority(hp(false), 20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        k.poll_relays(25, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(true), 40, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "no relay moves: keyed at the edge");
        // Released during the wait: no key when the relays settle (the request must still be held).
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(false), 5, &mut tx, &ctx(), &mut rf);
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, None));
        // The key rule is judged when the wait ends: armed no more, no key.
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
        k.poll_relays(10, &mut tx, &KeyContext { pa_enabled: false, ..ctx() }, &mut rf);
        assert_eq!(k.keyed(), None, "PA enable cleared by the end of the wait");
    }

    #[test]
    fn atu_tune_while_an_edge_waits_for_the_relays_is_keyed_t_a3_56_g1() {
        // A waiting edge counts as keyed (B11.6a; A3.9a item 3), so ATU_TUNE gets KEYED and
        // nothing keys; the edge goes on waiting and keys at t_settle (fw-m2's PLAN 23 map, G1).
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_relays(Some(relays()));
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt));
        assert_eq!(k.atu_tune(1, 5, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)));
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "the waiting edge keys");
    }

    #[test]
    fn an_rf_path_change_while_an_edge_waits_refuses_the_edge_and_applies_t_a3_30_g2() {
        // A3.9a item 3: an antenna or ATU change during the wait refuses the waiting request, not
        // latched, and the change itself applies (fw-m2's PLAN 23 map, G2).
        let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt));
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()), "the change applies");
        assert_eq!((k.keyed(), k.relay_wait()), (None, None), "the edge is refused");
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "not latched: no key when the relays settle");
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
        // The ATU_MODE write takes the same path: applied, the waiting edge refused.
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Ok(()));
        assert_eq!((k.atu_mode(&tx), k.relay_wait()), (1, None));
        // A new edge after it waits again and keys at t_settle.
        k.on_high_priority(hp(false), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(hp(true), 30, &mut tx, &ctx(), &mut rf);
        k.poll_relays(45, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
    }

    #[test]
    fn the_tune_cycle_keys_through_the_relay_wait_and_ends_failed_if_the_wait_ends_without_a_key_a3_9b_g3() {
        // A3.9b item 2: before RF the cycle switches the RF path to the TX state of the TX
        // frequency in force and waits until the relays have settled (A3.9a items 2, 3); the cycle
        // runs from the write (ATU_STATE 2, ATU_TUNE 1). It ends unkeyed in every case (item 6):
        // aborted or refused during the wait, ATU_STATE 4 (fw-m2's PLAN 23 map, G3).
        let tune_at = |hz: u64| {
            let (mut tx, mut k, mut rf) = atu_path();
            k.set_relays(Some(relays()));
            k.on_high_priority(Requests { duc0: Some(word(hz)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
            (tx, k, rf)
        };
        let (mut tx, mut k, mut rf) = tune_at(14_100_000);
        assert_eq!(k.atu_tune(1, 1, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Atu)), "no RF before the relays settle");
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
        assert_eq!((k.atu_state(&tx), k.atu_tune_in_force()), (2, 1));
        // ATU_TUNE 1 again during the wait: the cycle already runs, a no-op (Table B8-2).
        assert_eq!(k.atu_tune(1, 2, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::NoOp));
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "t_settle runs from the edge at 1 ms");
        assert!(k.poll_relays(11, &mut tx, &ctx(), &mut rf));
        assert_eq!((k.keyed(), k.relay_wait(), k.atu_state(&tx)), (Some(Source::Atu), None, 2), "keyed at t_settle");
        // Aborted (ATU_TUNE 0) during the wait: no key, the cycle ends failed, unkeyed.
        let (mut tx, mut k, mut rf) = tune_at(14_100_000);
        k.atu_tune(1, 1, &mut tx, &ctx(), &mut rf).unwrap();
        assert_eq!(k.atu_tune(0, 5, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
        assert_eq!((k.relay_wait(), k.atu_state(&tx), k.atu_tune_in_force()), (None, 4, 0));
        k.poll_relays(20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        // Refused during the wait by an RF-path change (G2): the cycle ends failed too.
        let (mut tx, mut k, mut rf) = tune_at(14_100_000);
        k.atu_tune(1, 1, &mut tx, &ctx(), &mut rf).unwrap();
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()));
        assert_eq!((k.relay_wait(), k.atu_state(&tx)), (None, 4));
        k.poll_relays(20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
    }

    #[test]
    fn poll_relays_every_pass_keys_once_at_t_settle_and_is_a_no_op_without_relays_m4_step_3_point_3() {
        // As p2.rs tick: every pass (here every ms) after the key path's own tick.
        let hp = Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() };
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp, 0, &mut tx, &ctx(), &mut rf);
        let changed: std::vec::Vec<u64> = (1..=50).filter(|&t| k.poll_relays(t, &mut tx, &ctx(), &mut rf)).collect();
        assert_eq!(changed, [10], "TX_STATE changes once, at t_settle");
        assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1);
        // No relays (this build): polling changes nothing and keys nothing.
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(Requests { ptt: false, ..hp }, 0, &mut tx, &ctx(), &mut rf);
        assert!((1..=50).all(|t| !k.poll_relays(t, &mut tx, &ctx(), &mut rf)));
        assert_eq!((k.keyed(), k.relay_wait()), (None, None));
    }

    #[test]
    fn rf_path_ready_comes_from_the_relays_never_from_the_board_m4_step_3_point_5() {
        // The board's key context always says the RF path is not ready (p2.rs key_ctx); only the
        // relays make it ready, once switched and settled (A3.1a, A3.1b).
        let board = KeyContext { rf_path_ready: false, ..ctx() };
        let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
        // No relays (this build): every key refused, not latched.
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(hp(true), 0, &mut tx, &board, &mut rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, None));
        assert!(!k.poll_relays(20, &mut tx, &board, &mut rf));
        assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
        // With relays: the first key waits t_settle and keys; the next one, with the TX state in
        // place and settled and RF gone, keys at its edge, under the same board context.
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        k.on_high_priority(hp(true), 0, &mut tx, &board, &mut rf);
        k.poll_relays(10, &mut tx, &board, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        k.on_high_priority(hp(false), 20, &mut tx, &board, &mut rf);
        k.poll_relays(30, &mut tx, &board, &mut rf);
        k.on_high_priority(hp(true), 40, &mut tx, &board, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "keyed at the edge, no relay moved");
    }

    #[test]
    fn during_a_relay_wait_a_retune_to_another_band_refuses_and_a_session_end_cancels_m4_step_3() {
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(relays()));
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt));
        // A DUC0 in another tx_band entry during the wait: refused, not latched.
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(7_100_000)), ..Default::default() }, 5, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), None);
        k.poll_relays(30, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "not latched");
        // A session end cancels a wait; the relays stay known.
        k.on_high_priority(Requests { ptt: false, duc0: Some(word(7_100_000)), ..Default::default() }, 40, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(7_100_000)), ..Default::default() }, 60, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt), "7 MHz needs another state: waits");
        k.session_end();
        assert_eq!(k.relay_wait(), None);
        assert!(k.relays.is_some(), "the relays are the radio's");
        // Without relays (this build) nothing waits: the key is tried at once, as before.
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.relay_wait()), (Some(Source::Ptt), None));
    }

    #[test]
    fn a_band_at_0_w_is_outside_the_transmit_ranges_0084() {
        // 0084 (a): with the 14 MHz band closed (C-3 limit 0 W), 14.1 MHz is not a transmit range
        // in force: the caller's freq_in_range is false (no key, not latched, TX_STATE bit 3), and
        // a retune into it while keyed unkeys with reason 4 and LIMIT_TX_FREQ; other bands are open.
        let (mut tx, mut k, mut rf) = path();
        let b14 = tx_state_in(0, 14_100_000).unwrap();
        k.set_closed_bands(1 << b14);
        assert_eq!(k.state_of(14_100_000), None, "closed");
        assert_eq!(k.state_of(7_100_000), tx_state_in(0, 7_100_000), "open");
        // Keyed on 7.1 MHz, then a packet with DUC0 at 14.1 MHz: unkey with LIMIT_TX_FREQ first.
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(7_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        assert_eq!(k.tx_state() >> 16, (LIMIT_TX_FREQ_ID as u32) << 8 | UnkeyReason::Limit as u32);
        // The caller's key context for a new edge there reads out of range (p2.rs key_ctx), so the
        // edge does not key and sets bit 3; it is not latched.
        let mut c = ctx();
        c.freq_in_range = k.state_of(14_100_000).is_some();
        k.on_high_priority(Requests { ptt: false, duc0: Some(word(14_100_000)), ..Default::default() }, 20, &mut tx, &c, &mut rf);
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 40, &mut tx, &c, &mut rf);
        assert_eq!((k.keyed(), k.tx_state() & 0b1000), (None, 0b1000));
        // A session end keeps the closed bands (they come from the configuration, not the session).
        k.session_end();
        assert_eq!(k.state_of(14_100_000), None);
        // Reopened.
        k.set_closed_bands(0);
        assert!(k.state_of(14_100_000).is_some());
    }

    #[test]
    fn with_50_mhz_at_0_w_a_ptt_edge_at_50_1_mhz_does_not_key_and_sets_bit_3_t_a1_28() {
        // T-A1-28 (0084; 0079): while P-PWR-2 is pending the 50 MHz band (range 10, index 9) is
        // closed; a PTT edge with DUC0 at 50.1 MHz does not key and sets TX_STATE bit 3.
        let (mut tx, mut k, mut rf) = path();
        assert_eq!(tx_state_in(0, 50_100_000), Some(9), "50.1 MHz is range 10");
        k.set_closed_bands(1 << 9);
        assert_eq!(k.state_of(50_100_000), None, "closed");
        let mut c = ctx();
        c.freq_in_range = k.state_of(50_100_000).is_some();
        k.on_high_priority(Requests { ptt: false, duc0: Some(word(50_100_000)), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(50_100_000)), ..Default::default() }, 20, &mut tx, &c, &mut rf);
        assert_eq!((k.keyed(), k.tx_state() & 0b1000), (None, 0b1000));
    }

    #[test]
    fn atu_tune_in_a_band_at_0_w_is_not_keyable_0084() {
        // 0084 point 2 (fw review L3): with the 14 MHz band closed, ATU_TUNE there gets
        // NOT_KEYABLE (the caller's key context reads the frequency out of range); not latched,
        // nothing keyed; the same tune on an open band starts.
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_closed_bands(1 << tx_state_of(14_100_000).unwrap());
        k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        let mut c = ctx();
        c.freq_in_range = k.state_of(14_100_000).is_some();
        assert_eq!(k.atu_tune(1, 10, &mut tx, &c, &mut rf), Err(WriteReject::NotKeyable));
        assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0));
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..Default::default() }, 20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, 30, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
    }

    #[test]
    fn each_key_takes_the_drive_map_of_its_own_band_from_the_stored_set_and_a_band_without_one_keys_at_0_0085() {
        // P-PWR-1 one set per band (calset::drive_maps_of_set): 40 m maps 100 W at 255, 20 m
        // 50 W at 255; 30 m has none (its set's power fell). L = 25 W, class CW.
        let b40 = tx_state_of(7_100_000).unwrap();
        let b20 = tx_state_of(14_100_000).unwrap();
        let b30 = tx_state_of(10_120_000).unwrap();
        let m40 = crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap();
        let m20 = crate::drive::DriveMap::new(&[(0, 0), (255, 50_000)]).unwrap();
        let mut maps = [None; TX_RANGES.len()];
        maps[b40] = Some(m40);
        maps[b20] = Some(m20);
        let (mut tx, mut k, mut rf) = path();
        k.set_drive_maps(Some(maps));
        assert_eq!(k.drive_map, None, "no DUC0 frequency yet: no band, no map");
        let mut c = ctx();
        c.limit_mw = 25_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        let key = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, hz: u64, t: u64| {
            k.on_high_priority(Requests { duc0: Some(word(hz)), ptt: true, drive: Some(255), seq: t as u32, ..Default::default() }, t, tx, &c, rf);
            let d = k.drive_in_force();
            k.on_high_priority(Requests { duc0: Some(word(hz)), ptt: false, drive: Some(255), seq: t as u32 + 1, ..Default::default() }, t + 5, tx, &c, rf);
            d
        };
        // 40 m: 25 W of 100 W, drive 63 (63 * 100 W / 255 = 24.7 W; 64 would be 25.1 W).
        assert_eq!(key(&mut k, &mut tx, &mut rf, 7_100_000, 0), 63);
        assert_eq!(k.drive_map, Some(m40));
        // 20 m: 25 W of 50 W, drive 127; each key takes its own band's map.
        assert_eq!(key(&mut k, &mut tx, &mut rf, 14_100_000, 20), 127);
        assert_eq!(k.drive_map, Some(m20));
        // 30 m, no map for the band: the cap is 0 (fail closed), whatever the host asks.
        assert_eq!(key(&mut k, &mut tx, &mut rf, 10_120_000, 40), 0);
        assert_eq!(k.drive_map, None);
        // Back on 40 m: its map again.
        assert_eq!(key(&mut k, &mut tx, &mut rf, 7_100_000, 60), 63);
        // The maps are the radio's: kept over a session end.
        k.session_end();
        k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ..Default::default() }, 80, &mut tx, &c, &mut rf);
        let kept = k.drive_maps;
        assert_eq!(kept, Some(maps), "kept");
        k.set_drive_maps(kept);
        assert_eq!(k.drive_map, Some(m20));
        // A set without P-PWR-1: no map anywhere, the cap 0 on every band.
        k.set_drive_maps(None);
        assert_eq!(k.drive_map, None);
        assert_eq!(maps[b30], None, "30 m was given no map");
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn the_flag_keeps_the_rows_of_the_set_and_the_build_and_fills_only_the_pending_ones_a3_4c() {
        let (_tx, mut k, _rf) = path();
        let row = crate::limits::FwdLimits { detector: crate::limits::Detector::Pep, p_ssb_mean_mw: 25_000, pep_margin_permille: 50 };
        let swr = crate::limits::SwrLimits { s1_x1000: 1500, s2_x1000: 3000, p_min_mw: 1000, p_swr_mw: 50_000 };
        k.set_calibrated_rows(crate::limits::Thresholds { fwd: Some(row), swr: Some(swr), ..crate::limits::Thresholds::PENDING });
        k.set_measurement(Some((5_000, 25)));
        assert_eq!(k.limits.fwd_row(), Some(row), "set: the forward row kept");
        assert_eq!(k.limits.thresholds().swr, Some(swr), "the build's SWR row over the provisional one");
        assert_eq!(k.limits.thresholds().pa_temp, crate::limits::Thresholds::provisional().pa_temp, "a pending row: the provisional one");
        k.set_measurement(None);
        assert_eq!(k.limits.fwd_row(), Some(row), "cleared: the forward row kept");
        assert_eq!(k.limits.thresholds().pa_temp, None, "cleared: pending again");
        // Kept over a session end, and the flag with it.
        k.set_measurement(Some((5_000, 25)));
        k.session_end();
        assert_eq!((k.limits.thresholds().swr, k.limits.thresholds().fwd), (Some(swr), Some(row)));
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn under_the_flag_a_band_without_a_map_keys_at_the_flags_drive_cap_not_0_m1() {
        // fw-m2's M1 on fe0f7455: a measurement build's key under the flag on a band the stored
        // set gives no map is capped by the flag's drive cap (0105 item 4, as before P-PWR-1); a
        // band with a map takes the map's cap and the flag's cap does not apply.
        let b40 = tx_state_of(7_100_000).unwrap();
        let mut maps = [None; TX_RANGES.len()];
        maps[b40] = Some(crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap());
        let (mut tx, mut k, mut rf) = path();
        k.set_drive_maps(Some(maps));
        k.set_measurement(Some((5_000, 25)));
        let c = KeyContext { limit_mw: 100_000, class: Some(crate::limits::ModeClass::CwFm), ..ctx() };
        k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ptt: true, drive: Some(255), seq: 1, ..Default::default() }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert_eq!(k.drive_in_force(), 25, "20 m without a map: the flag's cap");
        k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ptt: false, drive: Some(255), seq: 2, ..Default::default() }, 10, &mut tx, &c, &mut rf);
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(255), seq: 3, ..Default::default() }, 20, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 255, "40 m with its map: the map's cap at L, not the flag's");
    }

    #[test]
    fn the_forward_power_row_judges_a_keyed_sample_against_the_keys_l_and_class_not_an_internal_error() {
        // emu's T-A3-80 on 7b9b77bd: samples from the board carry no L and no class; the key
        // path fills in those of the key in force, so the row judges them (A3.4c, Table A3-3).
        use crate::limits::{Detector, FwdLimits, FwdWindow, ModeClass, Sample};
        let (mut tx, mut k, mut rf) = path();
        k.limits.set_fwd(Some(FwdLimits { detector: Detector::Pep, p_ssb_mean_mw: 25_000, pep_margin_permille: 50 }));
        let mut c = ctx();
        c.limit_mw = 50_000;
        c.class = Some(ModeClass::Ssb);
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(255), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        let at = |t: u64, pep: u32| Sample { now_ms: t, fwd_mw: Some(pep), fwd_window: Some(FwdWindow { mean_mw: pep / 4, pep_mw: Some(pep), carrier_mw: Some(pep / 4), crest_x1000: Some(4000) }), ..Default::default() };
        // A zero reading, and one at L: inside, nothing happens.
        for (t, p) in [(10, 0), (20, 50_000)] {
            let r = k.on_sample(at(t, p), false, &mut tx, &mut rf);
            assert_eq!((r.fault, r.lower_drive), (None, 0), "{p} mW");
        }
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // Above this key's L (50 W, not the built-in 100 W): REDUCE, not an internal error.
        let r = k.on_sample(at(30, 60_000), false, &mut tx, &mut rf);
        assert_eq!(r.fault, None);
        assert_ne!(r.lower_drive, 0, "REDUCE: the drive lowered");
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // Unkeyed samples carry no L or class: the row does not act on them.
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: false, ..Default::default() }, 40, &mut tx, &c, &mut rf);
        assert_eq!(k.on_sample(at(50, 60_000), false, &mut tx, &mut rf).fault, None);
    }

    #[test]
    fn every_way_into_keyed_gives_the_forward_rows_samples_the_keys_l_and_class_q1() {
        // fw-m2's Q1 on 0ed25e4a: only try_key sets the source, and it sets L and the class first;
        // so PTT, the CW keyer (break-in CWX), a re-key inside the hang delay and an ATU tune all
        // carry them, and a keyed sample with the row live is never the row's internal error.
        use crate::limits::{Detector, FwdLimits, FwdWindow, Sample};
        let row = Some(FwdLimits { detector: Detector::Pep, p_ssb_mean_mw: 25_000, pep_margin_permille: 50 });
        let sample = |t: u64| Sample { now_ms: t, fwd_mw: Some(0), fwd_window: Some(FwdWindow { mean_mw: 0, pep_mw: Some(0), carrier_mw: Some(0), crest_x1000: Some(1000) }), ..Default::default() };
        let judged = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, t: u64, what: &str| {
            assert!(k.keyed().is_some(), "{what}: keyed");
            let r = k.on_sample(sample(t), false, tx, rf);
            assert_eq!(r.fault, None, "{what}: no internal error");
        };
        // PTT.
        let (mut tx, mut k, mut rf) = path();
        k.limits.set_fwd(row);
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        judged(&mut k, &mut tx, &mut rf, 1, "PTT");
        // The CW keyer: a break-in paddle edge keys by itself (no class declared: AM's bound).
        let (mut tx, mut k, mut rf) = path();
        k.limits.set_fwd(row);
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..cwx(true, false) }, 0, &mut tx, &ctx(), &mut rf);
        judged(&mut k, &mut tx, &mut rf, 1, "CWX");
        // Released: the hang delay holds the key (no new try_key), then a paddle inside it goes on.
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..cwx(false, false) }, 30, &mut tx, &ctx(), &mut rf);
        for t in 31..150 {
            k.tick(t, 1000, 60_000, &mut tx, &mut rf);
        }
        judged(&mut k, &mut tx, &mut rf, 150, "in the hang delay");
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..cwx(true, false) }, 160, &mut tx, &ctx(), &mut rf);
        judged(&mut k, &mut tx, &mut rf, 161, "re-keyed in the hang delay");
        // An ATU tune cycle (the tune carrier, CW/FM's bound).
        let (mut tx, mut k, mut rf) = atu_path();
        k.limits.set_fwd(row);
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, 1, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        judged(&mut k, &mut tx, &mut rf, 2, "ATU tune");
    }

    #[test]
    fn limit_swr_and_limit_pa_temp_tighten_s2_s1_and_t3_of_the_rows_never_loosen_them_t_a3_03() {
        use crate::limits::{SwrLimits, TempLimits, Thresholds};
        let (_tx, mut k, _rf) = path();
        let swr = SwrLimits { s1_x1000: 2_000, s2_x1000: 3_000, p_min_mw: 1_000, p_swr_mw: 50_000 };
        let temp = TempLimits { t_mc: [50_000, 60_000, 70_000, 80_000], hyst_mc: 5_000, p_temp_mw: 40_000 };
        k.set_calibrated_rows(Thresholds { swr: Some(swr), pa_temp: Some(temp), ..Thresholds::PENDING });
        // S2 2.5: S2 replaced, S1 stays 2.0; S2 1.5: S1 becomes 1.5 too. T3 65 degC.
        k.set_limit_overrides(Some(2_500), Some(65_000));
        let th = k.limits.thresholds();
        assert_eq!((th.swr.unwrap().s1_x1000, th.swr.unwrap().s2_x1000, th.pa_temp.unwrap().t_mc[2]), (2_000, 2_500, 65_000));
        k.set_limit_overrides(Some(1_500), None);
        let th = k.limits.thresholds();
        assert_eq!((th.swr.unwrap().s1_x1000, th.swr.unwrap().s2_x1000, th.pa_temp.unwrap().t_mc[2]), (1_500, 1_500, 70_000));
        // A looser value never loosens the row.
        k.set_limit_overrides(Some(9_000), Some(90_000));
        let th = k.limits.thresholds();
        assert_eq!((th.swr.unwrap().s2_x1000, th.pa_temp.unwrap().t_mc[2]), (3_000, 70_000));
        // Kept over a session end; without rows nothing to tighten.
        k.set_limit_overrides(Some(2_500), None);
        k.session_end();
        assert_eq!(k.limits.thresholds().swr.unwrap().s2_x1000, 2_500);
        let (_tx, mut k, _rf) = path();
        k.set_limit_overrides(Some(2_500), Some(65_000));
        assert_eq!((k.limits.thresholds().swr, k.limits.thresholds().pa_temp), (None, None));
    }

    #[test]
    fn a_t3_at_or_below_t2_or_t1_lowers_them_in_force_t4_unchanged_and_0_restores_them_0138() {
        // 0138 (a), Table A3-2, T-A3-03: T2 in force the lower of T2 and T3, T1 the lower of T1
        // and that T2; T4 unchanged; nothing stored.
        use crate::limits::{Sample, TempLimits, Thresholds};
        let temp = TempLimits { t_mc: [50_000, 60_000, 70_000, 80_000], hyst_mc: 5_000, p_temp_mw: 40_000 };
        let t = |k: &KeyPath| k.limits.thresholds().pa_temp.unwrap().t_mc;
        let (_tx, mut k, _rf) = path();
        k.set_calibrated_rows(Thresholds { pa_temp: Some(temp), ..Thresholds::PENDING });
        // Above T2: T1 and T2 as they are.
        k.set_limit_overrides(None, Some(65_000));
        assert_eq!(t(&k), [50_000, 60_000, 65_000, 80_000]);
        // Between T1 and T2: T2 follows, T1 stays.
        k.set_limit_overrides(None, Some(55_000));
        assert_eq!(t(&k), [50_000, 55_000, 55_000, 80_000]);
        // Below T1: both follow.
        k.set_limit_overrides(None, Some(40_000));
        assert_eq!(t(&k), [40_000, 40_000, 40_000, 80_000]);
        // At T2 exactly: T2 unchanged in value.
        k.set_limit_overrides(None, Some(60_000));
        assert_eq!(t(&k), [50_000, 60_000, 60_000, 80_000]);
        // 0 (back to the persistent value): T1 and T2 restored with T3.
        k.set_limit_overrides(None, None);
        assert_eq!(t(&k), temp.t_mc);
        // Rising temperature with T3 at 40 degC, keyed: the PA temperature's LIMIT_STATUS bit
        // (WARN, REDUCE) and the P_temp cap no later than the unkey; no row skipped.
        k.set_limit_overrides(None, Some(40_000));
        let mut first_limiting = None;
        let mut first_cap = None;
        let mut unkey_at = None;
        for (i, mc) in (20_000..=45_000).step_by(500).enumerate() {
            let o = k.limits.step(&Sample { now_ms: i as u64 * 10, keyed: true, pa_temp_mc: Some(mc), ..Default::default() });
            if first_limiting.is_none() && k.limits.limit_status() & 1 << crate::limits::id::PA_TEMP != 0 {
                first_limiting = Some(mc);
            }
            if first_cap.is_none() && o.cap_mw == Some(40_000) {
                first_cap = Some(mc);
            }
            if unkey_at.is_none() && o.unkey == Some(crate::limits::id::PA_TEMP) {
                unkey_at = Some(mc);
            }
        }
        let u = unkey_at.expect("unkeyed at T3");
        assert_eq!(u, 40_000);
        assert!(first_limiting.is_some_and(|w| w <= u) && first_cap.is_some_and(|c| c <= u), "{first_limiting:?} {first_cap:?} {u}");
    }

    #[test]
    fn the_drive_is_capped_at_the_key_before_rf_0085() {
        // 0085 (a): with a test map (25 W at 128, 100 W at 255) and L = 5 W, a key at host drive
        // 255 commands at most the drive of 5 W from the key on; L of 100 W leaves 255.
        let m = crate::drive::DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(m);
        let mut c = ctx();
        c.limit_mw = 5_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(255), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        let d = k.drive_in_force();
        assert!(m.power_mw(d) <= 5_000 && d < 255, "capped at {d}");
        // The host lowers its drive below the cap: the lower one acts.
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(10), ..Default::default() }, 10, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 10);
        // Unkeyed: nothing commanded.
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: false, drive: Some(255), ..Default::default() }, 20, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 0);
        // L = 100 W at the next key: full drive.
        c.limit_mw = 100_000;
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(255), ..Default::default() }, 40, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 255);
        // P-PWR-1 pending: the cap is 0 (no key can happen then anyway: NOT_CALIBRATED).
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ptt: true, drive: Some(255), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 0);
    }

    #[test]
    fn the_cap_takes_the_bands_own_c3_limit_0085_m1() {
        // fw review M1: C-3 5 W on 14 MHz, session or built-in 100 W: the cap's power is at most
        // 5 W on 14 MHz and 100 W (full drive) on 7 MHz.
        let m = crate::drive::DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
        let at = |hz: u64, on: bool| Requests { ptt: on, drive: Some(255), duc0: Some(word(hz)), ..Default::default() };
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(m);
        let mut limits = [100_000u32; TX_RANGES.len()];
        limits[tx_state_of(14_100_000).unwrap()] = 5_000;
        k.set_band_limits(limits);
        let mut c = ctx();
        c.limit_mw = 100_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        k.on_high_priority(at(14_100_000, true), 0, &mut tx, &c, &mut rf);
        let d = k.drive_in_force();
        assert!(m.power_mw(d) <= 5_000 && d < 255, "14 MHz capped at {d}");
        k.on_high_priority(at(14_100_000, false), 10, &mut tx, &c, &mut rf);
        k.on_high_priority(at(7_100_000, true), 30, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 255, "7 MHz: 100 W");
        // A session end keeps the band limits and the map (they are the configuration's and the
        // radio's): the next session's key on 14 MHz is capped at 5 W again.
        k.on_high_priority(at(7_100_000, false), 40, &mut tx, &c, &mut rf);
        k.session_end();
        k.on_high_priority(at(14_100_000, true), 60, &mut tx, &c, &mut rf);
        let d = k.drive_in_force();
        assert!(m.power_mw(d) <= 5_000 && d < 255, "after a session end, 14 MHz capped at {d}");
    }

    #[test]
    fn a_tune_cycle_with_no_class_is_capped_at_l_0085_l4() {
        // fw review L4: no class declared: a tune cycle (a constant carrier) is capped at L, not
        // at the AM carrier bound; any other source at the AM bound.
        use crate::drive::drive_cap;
        use crate::limits::ModeClass;
        let m = crate::drive::DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
        assert_eq!(drive_cap(Some(&m), 100_000, ModeClass::CwFm), 255);
        assert_eq!(drive_cap(Some(&m), 100_000, ModeClass::Am), 128);
        let (mut tx, mut k, mut rf) = atu_path();
        k.drive_map = Some(m);
        let mut c = ctx();
        c.limit_mw = 100_000;
        c.class = None;
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), drive: Some(255), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        k.tune_drive = 255;
        k.atu_tune(1, 10, &mut tx, &c, &mut rf).unwrap();
        assert_eq!(k.drive_in_force(), 255, "the tune cycle at L");
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_session_end_keeps_the_key_path_s_measurement_flag_for_the_board_to_clear_it_everywhere() {
        // fw-m2's review of 648b2a1 (blocker): session_end reset the key path's flag with
        // KeyPath::new while the server kept its cap, so measurement::sync saw "flag set by
        // command" and set it again. It is kept, as the band limits are; sync then sees the TX
        // core's flag dropped (TxCore::drop at the session end) and clears it everywhere
        // (g7250_radio::mgmt::write::flag_sync).
        let (_tx, mut k, _rf) = path();
        k.set_measurement(Some((5_000, 25)));
        k.session_end();
        assert_eq!(k.measurement(), Some((5_000, 25)));
        k.set_measurement(None);
        k.session_end();
        assert_eq!(k.measurement(), None);
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn the_measurement_flag_keeps_the_rf_while_not_keyed_row_of_the_stored_set() {
        // The row comes from the set (P-SEN-1, P-SEN-3), not the flag: setting and clearing the
        // flag changes the other rows only.
        let (_tx, mut k, _rf) = path();
        let r = crate::limits::RfNotKeyed { threshold_mw: 50, t_blank_ms: 2, min_gap_ms: 20 };
        // Given as the board gives it (p2.rs calibration_changed: set_calibrated_rows).
        k.set_calibrated_rows(crate::limits::Thresholds { rf_not_keyed: Some(r), ..crate::limits::Thresholds::PENDING });
        k.set_measurement(Some((5_000, 25)));
        assert_eq!(k.limits.rf_not_keyed_row(), Some(r));
        k.set_measurement(None);
        assert_eq!(k.limits.rf_not_keyed_row(), Some(r));
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn under_the_measurement_flag_the_drive_is_capped_at_its_drive_cap_before_p_pwr_1_0105() {
        // 0105 item 4 (a321d95): before P-PWR-1 (no drive map) a key under the flag is capped at
        // the flag's drive cap instead of 0; the provisional limits are in force while set.
        let mut c = ctx();
        c.limit_mw = 100_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        let at = |r: Requests| Requests { duc0: Some(word(7_030_000)), ..r };
        let (mut tx, mut k, mut rf) = path();
        k.set_measurement(Some((5_000, 25)));
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 0, &mut tx, &c, &mut rf);
        assert_eq!((k.keyed(), k.drive_in_force()), (Some(Source::Ptt), 25), "byte 345 at 255: the drive cap");
        k.on_high_priority(at(Requests { drive: Some(10), ..ptt(true) }), 5, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 10, "a lower byte 345 is taken");
        // SWR above 2.0 unkeys at once (the provisional S2), as no release build would.
        let r = k.on_sample(Sample { now_ms: 6, fwd_mw: Some(1_000), rev_mw: Some(200), ..Default::default() }, false, &mut tx, &mut rf);
        assert!(r.changed && k.keyed().is_none(), "SWR 2.6 > 2.0: UNKEY");
        // Cleared: the drive cap goes back to 0 without a map, the rows wait again.
        k.set_measurement(None);
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(false) }), 20, &mut tx, &c, &mut rf);
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 40, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 0, "no flag, no map: 0");
        // With a map the flag's drive cap does not apply (the power cap acts through the map).
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap());
        k.set_measurement(Some((5_000, 25)));
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 0, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 255, "the map's cap at L (100 W)");
    }

    #[test]
    fn the_drive_in_force_is_the_lowest_of_all_four_bounds_at_once_f1_a() {
        // fw review F1-a: the host's drive (or the tune drive), 0085's cap set at the key, the
        // drive P-PWR-1 maps to the SWR or temperature cap, and the loop's reduction, held all at
        // once over a grid; the result is always the lowest, for every source, and 0 unkeyed.
        let maps = [crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap(), crate::drive::DriveMap::new(&[(0, 0), (64, 5_000), (128, 40_000), (255, 100_000)]).unwrap()];
        let drives = [0u8, 1, 7, 63, 64, 127, 128, 200, 254, 255];
        let caps_mw = [None, Some(0), Some(1), Some(4_999), Some(5_000), Some(20_000), Some(99_999), Some(100_000), Some(u32::MAX)];
        let lowered = [None, Some(0), Some(1), Some(50), Some(128), Some(255)];
        let mut n = 0u32;
        for map in maps {
            for source in [Source::Ptt, Source::Cwx, Source::Key, Source::Atu] {
                for &own in &drives {
                    for &key_cap in &drives {
                        for &cap in &caps_mw {
                            for &low in &lowered {
                                let mut k = KeyPath::new();
                                k.drive_map = Some(map);
                                k.source = Some(source);
                                if source == Source::Atu {
                                    k.tune_drive = own;
                                } else {
                                    k.host_drive = own;
                                }
                                k.drive_cap = key_cap;
                                k.reduce_cap_mw = cap;
                                k.reduce_lowered = low;
                                let want = [Some(own), Some(key_cap), cap.map(|mw| map.max_drive_for(mw)), low].into_iter().flatten().min().unwrap();
                                assert_eq!(k.drive_in_force(), want, "{source:?} own {own} key cap {key_cap} cap {cap:?} lowered {low:?}");
                                // Never above any bound, and the cap's drive stays within its power.
                                if let Some(mw) = cap {
                                    assert!(map.power_mw(k.drive_in_force()) <= mw.max(map.power_mw(0)));
                                }
                                k.source = None;
                                assert_eq!(k.drive_in_force(), 0, "unkeyed");
                                n += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(n, 2 * 4 * 10 * 10 * 9 * 6);
    }

    #[test]
    fn reduce_lowers_the_drive_in_force_for_every_source_0086_point_4() {
        // fw review F1; 0086 point 4 (spec/draft e690e00): REDUCE lowers the drive in force, the
        // lower of the host's byte 345 (capped at the key, 0085) and the reduced drive. A map and
        // an L (100 W, class CW/FM) whose cap at the key does not act here.
        let map = crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap();
        let mut c = ctx();
        c.limit_mw = 100_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        let ctx = || c;
        let swr = SwrLimits { s1_x1000: 2000, s2_x1000: 3000, p_min_mw: 1_000, p_swr_mw: 20_000 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
        k.drive_map = Some(map);
        let at = |r: Requests| Requests { duc0: Some(word(7_030_000)), ..r };
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 0, &mut tx, &ctx(), &mut rf);
        let full = k.drive_in_force();
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert!(full > map.max_drive_for(20_000), "{full}");
        // SWR 2.19, between S1 and S2: capped at the drive P-PWR-1 maps to P_swr.
        let r = k.on_sample(Sample { now_ms: 1, fwd_mw: Some(50_000), rev_mw: Some(7_000), ..Default::default() }, false, &mut tx, &mut rf);
        assert_eq!((r.cap_mw, k.keyed(), k.drive_in_force()), (Some(20_000), Some(Source::Ptt), map.max_drive_for(20_000)));
        assert!(map.power_mw(k.drive_in_force()) <= 20_000);
        assert_eq!(k.host_drive, 255, "byte 345 itself is not changed (0007 rule 4)");
        // Without a map no drive is known to stay below the cap: 0.
        k.drive_map = None;
        assert_eq!(k.drive_in_force(), 0);

        // The closed loop (forward power, supply): a step down per sample while a row asks.
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(map);
        k.on_high_priority(at(Requests { drive: Some(200), ..ptt(true) }), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.drive_in_force(), 200);
        let supply = 1 << crate::limits::id::SUPPLY_VOLTAGE;
        let fwd = 1 << crate::limits::id::FWD_POWER;
        k.fold_reduce(None, supply);
        assert_eq!(k.drive_in_force(), 175);
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 5, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.drive_in_force(), 175, "a higher byte 345 does not lift the reduction");
        k.fold_reduce(None, 0);
        assert!(k.drive_in_force() > 175, "the supply row stopped asking: lifted");
        let lifted = k.drive_in_force();
        k.fold_reduce(None, fwd);
        k.fold_reduce(None, 0);
        assert_eq!(k.drive_in_force(), lifted - lifted / 8, "forward power: held while the row is quiet");
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(false) }), 30, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(at(Requests { drive: Some(255), ..ptt(true) }), 60, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.drive_in_force(), lifted, "recovered at the next TX request");
    }

    #[test]
    fn one_drive_path_for_every_source_the_keyer_included_0086() {
        // 0086 (a): CWX keyed by the radio's own keyer transmits at the host's drive level, as
        // PTT does; drive 128 and 255 give those two drives (P-PWR-1 maps them to power). With
        // 0085: a map whose L (100 W) caps at full drive, so the cap does not act here.
        let map = crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap();
        let mut c = ctx();
        c.limit_mw = 100_000;
        c.class = Some(crate::limits::ModeClass::CwFm);
        let ctx = || c;
        for d in [128u8, 255] {
            let (mut tx, mut k, mut rf) = path();
            k.drive_map = Some(map);
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
            k.on_high_priority(Requests { duc0: Some(word(7_030_000)), cwx: true, dot: true, drive: Some(d), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
            assert_eq!(k.keyed(), Some(Source::Cwx));
            assert_eq!(k.drive_in_force(), d, "CWX at drive {d}");
            // A new drive level during the transmission applies to the keyer too.
            k.on_high_priority(Requests { duc0: Some(word(7_030_000)), cwx: true, dot: true, drive: Some(d / 2), ..Default::default() }, 10, &mut tx, &ctx(), &mut rf);
            assert_eq!(k.drive_in_force(), d / 2);
        }
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(map);
        k.on_high_priority(Requests { duc0: Some(word(7_030_000)), ptt: true, drive: Some(200), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.drive_in_force()), (Some(Source::Ptt), 200), "PTT the same path");
        k.on_high_priority(Requests { duc0: Some(word(7_030_000)), ptt: false, drive: Some(200), ..Default::default() }, 20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.drive_in_force(), 0, "unkeyed");
    }

    #[test]
    fn the_keyer_gets_the_capped_drive_before_the_key_and_every_pass_while_keyed_only_s2_3() {
        // 0085, 0086: the board writes DAC channel 1 from what the key path gives it. Before the
        // key: the drive in force of the source about to key, capped at the drive P-PWR-1 maps L
        // to; while keyed: every pass, following byte 345; unkeyed: never.
        let map = crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap();
        let mut c = ctx();
        c.limit_mw = 50_000; // L = 50 W: the cap is the drive mapped to 50 W, about half scale
        c.class = Some(crate::limits::ModeClass::CwFm);
        let cap = map.max_drive_for(50_000);
        assert!(cap > 0 && cap < 255);
        let (mut tx, mut k, mut rf) = path();
        k.drive_map = Some(map);
        let hp = |ptt: bool, d: u8| Requests { duc0: Some(word(7_030_000)), ptt, drive: Some(d), ..Default::default() };
        k.on_high_priority(hp(true, 255), 0, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        let at_key = rf.log.iter().position(|l| *l == "key").unwrap();
        assert_eq!(rf.drives, [(at_key, cap)], "once, before the key, capped");
        // Every pass while keyed: the capped drive, then a lower byte 345 at the next pass.
        k.tick(1, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(rf.drives.last(), Some(&(rf.log.len(), cap)));
        k.on_high_priority(hp(true, 40), 10, &mut tx, &c, &mut rf);
        k.tick(11, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(rf.drives.last().map(|d| d.1), Some(40));
        assert!(rf.drives.iter().all(|d| d.1 <= cap), "never above the cap: {:?}", rf.drives);
        // Unkeyed: no drive at any pass; 0 is the unkey sequence's own (keyseq::DriveWriter).
        k.on_high_priority(hp(false, 40), 20, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), None);
        let n = rf.drives.len();
        for t in 21..40 {
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
        }
        assert_eq!(rf.drives.len(), n, "unkeyed, nothing given");
    }

    #[test]
    fn the_arm_opens_nothing_only_a_keyed_transmission_pauses_the_tx_path_check_0088() {
        // 0088 (a): armed and unkeyed, the check runs (a forced pin gives TX_PATH_NOT_BLOCKED, as
        // unarmed: T-A3-61 turned around); keyed, and in the CW hang delay, it pauses.
        let (mut tx, mut k, mut rf) = path();
        assert_ne!(tx.state(), crate::tx::ArmState::Disarmed, "armed");
        assert!(!k.tx_path_open(), "armed and unkeyed: the check runs");
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.tx_path_open(), "keyed");
        k.on_high_priority(ptt(false), 50, &mut tx, &ctx(), &mut rf);
        assert!(!k.tx_path_open(), "unkeyed again, still armed: the check runs");
        // CW with break-in: through the element, its gap and the hang delay, open; after it, not.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        let mut open_until = 0;
        for t in 1..1_000u64 {
            if t % 10 == 0 {
                k.on_high_priority(cwx(t < 20, false), t, &mut tx, &ctx(), &mut rf);
            }
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
            if k.tx_path_open() {
                open_until = t;
            }
        }
        assert!((200..600).contains(&open_until), "open through the dot and its 200 ms hang delay, then closed: last open at {open_until}");
        assert!(k.keyed().is_none());
    }

    #[test]
    fn t3_and_t4_in_one_sample_unkey_as_the_faults_arm_drop_0107() {
        // 0107 point 4 for the caller: one sample from below T3 to T4 while keyed gives the T3
        // UNKEY and the T4 FAULT together; the key path reports the unkey as the fault's arm drop
        // (A3.5: the fault path drops the arm with reason 6), not as a limit unkey (reason 4 with
        // LIMIT_PA_TEMP), and the pair is one trip.
        let th = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { pa_temp: Some(th), ..Thresholds::PENDING });
        k.on_sample(Sample { now_ms: 0, pa_temp_mc: Some(20_000), ..Default::default() }, false, &mut tx, &mut rf);
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        let r = k.on_sample(Sample { now_ms: 20, pa_temp_mc: Some(95_000), ..Default::default() }, false, &mut tx, &mut rf);
        assert_eq!(r.fault, Some(crate::fault::code::PA_OVERTEMP));
        assert_ne!(k.tx_state() >> 16 & 0xFF, UnkeyReason::Limit as u32, "not a limit unkey");
        assert_eq!(k.trips, 1, "one trip");
    }

    #[test]
    fn an_rf_path_change_is_refused_while_keyed_and_ends_a_cw_hang_delay_0099() {
        // Unkeyed: applied.
        let (mut tx, mut k, mut rf) = path();
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()));
        // PTT keyed: KEYED, still keyed.
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Err(WriteReject::Keyed));
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // CWX in its hang delay, no element on: the hang delay ends (reason 6), then applied.
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 500));
        k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Err(WriteReject::Keyed), "an element is on");
        k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
        k.tick(200, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx), "in the hang delay");
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()));
        assert_eq!((k.keyed(), k.tx_state() >> 16 & 0xFF), (None, UnkeyReason::Retune as u32));
    }

    #[test]
    fn a_failed_tune_atu_state_4_does_not_block_keying_and_stays_until_the_next_cycle_a3_9b_item_7() {
        // A3.9b item 7 (PLAN 22): ATU_STATE 4 stays until the next tune cycle or an in/out change,
        // and does not block keying.
        let (mut tx, mut k, mut rf) = atu_path();
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        rf.atu = Some(false);
        k.tick(10, 500, 300_000, &mut tx, &mut rf);
        rf.atu = None;
        assert_eq!(k.atu_state(&tx), ATU_FAILED as u32);
        assert_eq!(k.keyed(), None);
        // A PTT edge keys with ATU_STATE 4 standing.
        k.on_high_priority(ptt(true), 100, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "ATU_STATE 4 does not block keying");
        assert_eq!(k.atu_state(&tx), ATU_FAILED as u32, "still 4 while keyed");
        k.on_high_priority(ptt(false), 200, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.atu_state(&tx)), (None, ATU_FAILED as u32), "and after the unkey");
        // The next tune cycle ends it.
        assert_eq!(k.atu_tune(1, 3_000, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!(k.atu_state(&tx), ATU_TUNING as u32);
    }

    #[test]
    fn atu_mode_not_calibrated_until_p_atu_1_then_in_or_out_0100() {
        // Before P-ATU-1: NOT_CALIBRATED, the mode reads 0, ATU_STATE stays 5.
        let (mut tx, mut k, mut rf) = path();
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Err(WriteReject::NotCalibrated));
        assert_eq!(k.atu_mode_write(2, &mut tx, &mut rf), Err(WriteReject::BadValue));
        assert_eq!((k.atu_mode(&tx), k.atu_state(&tx)), (0, ATU_UNKNOWN as u32));
        // With a simulated P-ATU-1: 1 and 0 give ATU_STATE 1 and 0.
        let (mut tx, mut k, mut rf) = atu_path();
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Ok(()));
        assert_eq!((k.atu_mode(&tx), k.atu_state(&tx)), (1, ATU_IN_LINE as u32));
        assert_eq!(k.atu_mode_write(0, &mut tx, &mut rf), Ok(()));
        assert_eq!((k.atu_mode(&tx), k.atu_state(&tx)), (0, ATU_BYPASS as u32));
        // While keyed: KEYED; during a tune cycle too.
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Err(WriteReject::Keyed));
        k.on_high_priority(ptt(false), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, 20, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Err(WriteReject::Keyed));
        // The cycle fails by itself: ATU_STATE 4, the mode stays 0 (bypass) as it was.
        rf.atu = Some(false);
        k.tick(30, 500, 300_000, &mut tx, &mut rf);
        assert_eq!((k.atu_state(&tx), k.atu_mode(&tx)), (ATU_FAILED as u32, 0));
        // A 4 ends at the next in/out change.
        assert_eq!(k.atu_mode_write(1, &mut tx, &mut rf), Ok(()));
        assert_eq!(k.atu_state(&tx), ATU_IN_LINE as u32);
        // Kept over a session end (same host, takeover); bypass when another host starts.
        k.session_end();
        assert_eq!(k.atu_mode(&tx), 1);
        k.atu_mode_default();
        assert_eq!((k.atu_mode(&tx), k.atu_state(&tx)), (0, ATU_BYPASS as u32));
    }

    #[test]
    fn a_tune_from_bypass_that_ends_tuned_leaves_the_atu_in_line_0100() {
        let (mut tx, mut k, mut rf) = atu_path();
        assert_eq!(k.atu_mode(&tx), 0);
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        rf.atu = Some(true);
        k.tick(10, 500, 300_000, &mut tx, &mut rf);
        assert_eq!((k.atu_state(&tx), k.atu_mode(&tx)), (ATU_TUNED as u32, 1));
    }

    #[test]
    fn an_rx_preamp_change_while_keyed_is_refused_0101() {
        // The register map refuses RX_PREAMP through rf_path_change (A3.9).
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Err(WriteReject::Keyed));
        k.on_high_priority(ptt(false), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()));
    }

    #[test]
    fn tuned_states_are_kept_in_ram_per_band_and_antenna_and_recalled_at_a_key_0103() {
        let at = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_antenna(1);
        // A tune on 14 MHz, antenna 1, that ends tuned: stored.
        k.on_high_priority(at(14_100_000, false), 0, &mut tx, &ctx(), &mut rf);
        k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf).unwrap();
        rf.atu_word = 0xA5;
        rf.atu = Some(true);
        k.tick(20, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.atu_stored(), Some(0xA5));
        // A key on 7 MHz: bypass (none stored); back on 14 MHz: the 14 MHz state.
        k.on_high_priority(at(7_100_000, true), 3_000, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(at(7_100_000, false), 3_010, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(at(14_100_000, true), 3_020, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.recalls, [None, Some(0xA5)]);
        // Per antenna: antenna 2 on 14 MHz has none.
        k.on_high_priority(at(14_100_000, false), 3_030, &mut tx, &ctx(), &mut rf);
        k.set_antenna(2);
        assert_eq!(k.atu_stored(), None);
        k.set_antenna(1);
        // A cycle that does not end tuned changes nothing.
        k.atu_tune(1, 6_000, &mut tx, &ctx(), &mut rf).unwrap();
        rf.atu_word = 0x5A;
        rf.atu = Some(false);
        k.tick(6_010, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.atu_stored(), Some(0xA5));
        // Kept over a session end; lost at a reset (a new key path): bypass on 14 MHz.
        k.session_end();
        k.on_high_priority(at(14_100_000, false), 9_000, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_stored(), Some(0xA5));
        let mut k = KeyPath::new();
        k.on_high_priority(at(14_100_000, false), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_stored(), None);
    }

    #[test]
    fn a_stop_packet_is_numbered_and_applies_none_of_its_fields_0108() {
        // Numbered mode on 14.1 MHz with drive 200; a stop packet newer than the last: acted on
        // (the caller ends the session), and its DUC0 and drive are not applied.
        let (mut tx, mut k, mut rf) = path();
        for n in 1..=3 {
            k.on_high_priority(Requests { seq: n, duc0: Some(word(14_100_000)), ..Default::default() }, n as u64, &mut tx, &ctx(), &mut rf);
        }
        assert!(k.order.numbered());
        assert!(k.stop_packet(4, 10, &mut tx, &mut rf));
        assert_eq!(k.tx_hz, Some(14_100_000), "the stop packet's DUC0 is not taken");
        // A stale stop packet (number not newer) is discarded: the session runs on; counted.
        let (mut tx, mut k, mut rf) = path();
        for n in 1..=3 {
            k.on_high_priority(nptt(n, false), n as u64, &mut tx, &ctx(), &mut rf);
        }
        k.on_high_priority(nptt(10, true), 100, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert!(!k.stop_packet(9, 110, &mut tx, &mut rf), "stale: no stop");
        assert_eq!(k.order.stale, 1);
        // Its PTT 0 still releases the key (B11.6a), arm kept.
        assert_eq!((k.keyed(), k.tx_state() >> 16 & 0xFF), (None, UnkeyReason::Released as u32));
        assert_ne!(tx.state(), crate::tx::ArmState::Disarmed);
        // Unnumbered (numbers 0, as [P2] gives them): every stop packet is acted on.
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(nptt(0, false), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.stop_packet(0, 5, &mut tx, &mut rf));
    }
}
