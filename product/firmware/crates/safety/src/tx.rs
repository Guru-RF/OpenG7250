// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Transmit gate of the safety core: arm handshake (spec B10.2), drop events (A3.2, Table
//! A3-1), the key rule's arm and edge conditions (A3.1a), `ATU_TUNE` (Table B8-2; 0032), and the
//! calibration gate (ON8ST, 2026-11-20: TX is part of r1.0, but can only be armed once the
//! measured values are in the spec; until then every TX request is rejected with
//! `NOT_CALIBRATED`).
//!
//! The gate is in the types. Keying needs a [`KeyPermit`]; only [`TxCore::tx_request`] makes
//! one, only while armed, and only from a [`Calibration`]. A `Calibration` is made only by
//! [`Calibration::from_measured`] from a complete [`Measured`] set. This build's set,
//! [`MEASURED`], is empty, so no `Calibration`, no arm and no key can exist at run time.
//!
//! Wire codes are those of Table B8-3 (spec at 0e075f2): arm reject 11 `TX_NOT_IMPLEMENTED`
//! (record `tx` bit 1 clear) comes before 12 `NOT_CALIBRATED` (record `tx` bit 4 clear, Annex P
//! parameters not set) in the order of B10.2 item 3. This is r1.0 firmware, so
//! [`TX_IMPLEMENTED`] is true (0036): an arm that meets every other condition gets 12 until the
//! calibration set is complete; 11 is reachable only in a host-test core with bit 1 clear.

/// `ARM_MAGIC` = 0x47375458, ASCII "G7TX" (Table B8-2 note; 0020 §7).
pub const ARM_MAGIC: u32 = 0x4737_5458;

/// Arm reject reasons, `TX_ARM_STATE` [15:8] (Table B8-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ArmReject {
    NotRunning = 2,
    WatchdogDisabled = 3,
    InFault = 4,
    Inhibited = 5,
    PttActive = 6,
    LevelNotActive = 7,
    Maintenance = 8,
    NoModeClass = 9,
    BadToken = 10,
    TxNotImplemented = 11,
    NotCalibrated = 12,
}

/// Record `tx` bit 1: TX implemented in this firmware (B4.8). r1.0 implements transmit (0036);
/// keying stays behind the calibration gate ([`Calibration`]).
pub const TX_IMPLEMENTED: bool = true;

/// Drop reasons, `TX_ARM_STATE` [23:16] (Table B8-3; Table A3-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DropReason {
    HostDisarm = 1,
    RunCleared = 2,
    Watchdog = 3,
    Takeover = 4,
    Reset = 5,
    Fault = 6,
    LinkDown = 8,
    SessionChanged = 9,
    LevelChange = 10,
    Maintenance = 11,
    Rediscovery = 12,
}

/// Write reject reasons, `WRITE_STATUS` [7:0] (Table B8-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WriteReject {
    UnknownAddress = 1,
    ReadOnly = 2,
    NotOwner = 3,
    BadValue = 4,
    LooserLimit = 5,
    Busy = 6,
    NotClearable = 7,
    Keyed = 8,
    NotArmed = 9,
    NotKeyable = 10,
    NotCalibrated = 11,
}

/// TX sources, `TX_STATE` [11:8] (Table B8-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Ptt,
    Cwx,
    Key,
    Atu,
}

/// What is missing before TX may be armed. Each item is a value the spec must hold, from
/// measurement on the radio ([HIS] HIS 85: bias, detector laws and conversion constants "must
/// be established by measurement"; HIS-08, HIS-11, HIS-12; 0032 item 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Measured {
    /// PA bias DAC words for channels 2, 7, 8 while transmitting (HIS 85, SPI2; HIS-12).
    pub bias_words: Option<[u16; 3]>,
    /// Drive DAC (channel 1) mapping from the P2 drive level (B10, 0007 rule 4; HIS-12).
    pub drive_map: Option<()>,
    /// Forward and reflected detector constants (HIS 85 ADC1 PF11, PA6; HIS-11; 0006).
    pub power_detector: Option<()>,
    /// SWR thresholds S1, S2 and the minimum forward power (Table A3-2; HIS-11, HIS-12).
    pub swr_limits: Option<()>,
    /// PA temperature thresholds T1-T4 and the NTC law (Table A3-2; HIS 85 PB1; HIS-11, HIS-12).
    pub temperature: Option<()>,
    /// Supply voltage and PA current scaling (HIS 85 PA1_C, PC4; HIS-11).
    pub supply: Option<()>,
    /// "RF while not keyed" threshold `P_rf_off` (Table A3-2).
    pub rf_off: Option<()>,
    /// T/R timing and relay settle times (A3.9a; HIS-07).
    pub tr_timing: Option<()>,
    /// The TX IQ underrun time, ms (B10.5; P-TIM-2, HIS-18): at least the key latency plus one
    /// DUC packet period, at most 500 ms; the check uses the lower of it and `KEYED_TIMEOUT`.
    pub underrun_ms: Option<u32>,
    /// P-SYS-9 (0050): the AXI SRAM range of the persist block (0x2401FF80-0x2401FFFF) is shown to survive a
    /// reset without power loss on the radio (RD-01, T-A3-60). Part of the freeze rule.
    pub reset_ram_kept: Option<()>,
    /// ATU latch meanings, safe values, tune power and timing (0032 item 2; HIS-08).
    pub atu: Option<AtuParams>,
}

impl Measured {
    pub const NONE: Measured = Measured {
        bias_words: None,
        drive_map: None,
        power_detector: None,
        swr_limits: None,
        temperature: None,
        supply: None,
        rf_off: None,
        tr_timing: None,
        underrun_ms: None,
        reset_ram_kept: None,
        atu: None,
    };

    /// Everything needed to arm TX (the ATU parameters are needed for `ATU_TUNE` only).
    pub const fn complete_for_tx(&self) -> bool {
        self.bias_words.is_some()
            && self.drive_map.is_some()
            && self.power_detector.is_some()
            && self.swr_limits.is_some()
            && self.temperature.is_some()
            && self.supply.is_some()
            && self.rf_off.is_some()
            && self.tr_timing.is_some()
            && matches!(self.underrun_ms, Some(2..=500))
            && self.reset_ram_kept.is_some()
    }
}

/// The ATU parameters of the pending-hardware list (P-ATU-1; 0032 item 2; HIS-08): what the
/// cycle of A3.9b needs from them so far. Latch meanings, safe values, tune power and where
/// states are stored come with the hardware facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtuParams {
    /// `LIMIT_ATU_TIME`: the longest tune cycle, ms (Table A3-2).
    pub time_limit_ms: u32,
}

/// The measured values of this build. Empty until the spec holds them; then filled from the
/// spec, never from the stock firmware or the EEPROM (clean room; [HIS] HIS 15 rule 3).
pub const MEASURED: Measured = Measured::NONE;

/// Proof that the measured values are complete. No public constructor besides
/// [`Calibration::from_measured`].
#[derive(Debug)]
pub struct Calibration {
    atu: Option<AtuParams>,
    underrun_ms: u32,
    /// The transmit bias while keyed, DAC codes of channels 2, 7, 8 (P-PWR-5; HIS 85).
    bias_words: [u16; 3],
    /// The provisional calibration of a measurement build (0105): the bias then comes from the
    /// stored set (0112), not from here.
    provisional: bool,
    _sealed: (),
}

/// The provisional calibration of a measurement build (0105 point 5): no ATU parameters, and the
/// underrun time at its upper bound of B10.5 (500 ms) until P-TIM-2 is measured; the provisional
/// limits are in limits.rs (`Thresholds::provisional`).
#[cfg(feature = "measurement")]
static PROVISIONAL: Calibration = Calibration { atu: None, underrun_ms: 500, bias_words: [0; 3], provisional: true, _sealed: () };

impl Calibration {
    pub fn from_measured(m: &Measured) -> Option<Calibration> {
        match (m.complete_for_tx(), m.underrun_ms) {
            (true, Some(u)) => Some(Calibration { atu: m.atu, underrun_ms: u, bias_words: m.bias_words.unwrap_or([0; 3]), provisional: false, _sealed: () }),
            _ => None,
        }
    }
}

/// Permission to key once, for one source. Made only by [`TxCore::tx_request`].
#[derive(Debug)]
pub struct KeyPermit<'a> {
    pub source: Source,
    _cal: &'a Calibration,
    bias: [u16; 3],
}

impl KeyPermit<'_> {
    /// The transmit bias for this key, DAC codes of channels 2, 7, 8 ([HIS] HIS 85): P-PWR-5 of
    /// the complete calibration; in a measurement build keyed under the flag (0105), P-PWR-5 of
    /// the stored set, complete or not, and 0 when the set holds none (0112 point 1).
    /// Only a key has a permit: unkeyed, the bias channels are at 0 as in the safe state (A3.6;
    /// 0112 point 2).
    pub fn bias(&self) -> [u16; 3] {
        self.bias
    }
}

/// Why a write to `TX_ARM` or a TX request was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Arm(ArmReject),
    /// The measured values are not in the spec yet. On the wire: see the module doc.
    NotCalibrated,
}

impl Refusal {
    /// The arm reject reason sent in `TX_ARM_STATE` [15:8] (Table B8-3).
    pub fn wire(self) -> u8 {
        match self {
            Refusal::Arm(r) => r as u8,
            Refusal::NotCalibrated => ArmReject::NotCalibrated as u8,
        }
    }
}

/// Facts about the session at the moment of an arm write (B10.2 item 3).
#[derive(Clone, Copy, Debug, Default)]
pub struct ArmContext {
    pub run: bool,
    pub watchdog_ok: bool,
    pub in_fault: bool,
    pub inhibit: bool,
    pub ptt_bit: bool,
    pub level1_active: bool,
    pub maintenance: bool,
    pub mode_class_declared: bool,
}

/// Facts at the moment of a TX request edge (A3.1a), besides the arm.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyContext {
    pub in_fault: bool,
    pub freq_in_range: bool,
    pub rf_path_ready: bool,
    pub pa_enabled: bool,
    pub mode_class_declared: bool,
    pub keyed_by_other: bool,
    /// General byte 37 bit [3] = 0 stands: frequency words, not phase words (B3.8; A3.1a).
    pub encoding_mismatch: bool,
    /// *L*, the forward-power limit in force for the band, PEP, mW (A3.4c), and the TX mode class
    /// in force: the drive cap at the key (0085).
    pub limit_mw: u32,
    pub class: Option<crate::limits::ModeClass>,
    /// P-PWR-5 of the stored calibration set, complete or not (calset; 0112): used only
    /// by a measurement build's key under the flag. `None` when the set holds none.
    pub set_bias: Option<[u16; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmState {
    Disarmed = 0,
    Armed = 1,
    Inhibited = 2,
}

/// The radio side of an unkey: called before every disarm (A3.2: "unkey first").
pub trait RfActuator {
    /// End RF now and return to the safe state ([HIS] HIS 85).
    fn unkey(&mut self);
}

/// Token source (B10.2 item 5): never 0, 0xFFFFFFFF or `ARM_MAGIC`, always different from the
/// previous token, and different across boots through the boot counter.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    boot: u32,
    seq: u32,
    last: u32,
}

impl Tokens {
    pub const fn new(boot_counter: u32) -> Self {
        Self { boot: boot_counter, seq: 0, last: 0 }
    }

    pub fn next_token(&mut self) -> u32 {
        loop {
            self.seq = self.seq.wrapping_add(1);
            // High half from the boot counter, low half from the sequence, mixed so that
            // neighbouring tokens differ in many bits; injective per (boot, seq) for seq < 2^16.
            let raw = (self.boot.wrapping_mul(0x9E37_79B9) & 0xFFFF_0000) | (self.seq & 0xFFFF);
            let t = raw ^ 0x5A5A_0000;
            if t != 0 && t != 0xFFFF_FFFF && t != ARM_MAGIC && t != self.last {
                self.last = t;
                return t;
            }
        }
    }
}

pub struct TxCore {
    state: ArmState,
    token: u32,
    generation: u8,
    last_reject: u8,
    last_drop: u8,
    keyed: Option<Source>,
    /// The arm was confirmed; TX requests key only on an edge after it (B10.2 item 4).
    confirmed: bool,
    tokens: Tokens,
    cal: Option<Calibration>,
    implemented: bool,
    /// The operator's measurement flag (0105; measurement build only; RAM only): every reset,
    /// session end and fault entry clears it.
    measurement: bool,
    /// A limit inhibit of Table A3-2 stands (the key path's limits): an armed core reads
    /// `TX_ARM_STATE` state 2 (Table B8-2).
    inhibit: bool,
    /// 0127: an `RF_PATH_TEST` wrote the ATU latches (measurement build only; RAM only, so the
    /// next start clears it). No safe value is known to restore them: every arm gets
    /// `NOT_CALIBRATED` and `ATU_STATE` reads 5 while it is set.
    atu_latches: bool,
}

/// Outcome of a write to `TX_ARM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmOutcome {
    /// Armed with a new generation: push `TX_ARM_STATE` (the confirmation).
    Armed,
    /// Already armed with this token: answered, no new generation (0020 §7).
    NoOp,
    Disarmed,
    Rejected(Refusal),
}

impl TxCore {
    /// State after any reset: disarmed, drop reason `RESET`, a new token (Table A3-1 event 5).
    pub fn new(boot_counter: u32, measured: &Measured) -> Self {
        let mut tokens = Tokens::new(boot_counter);
        let token = tokens.next_token();
        Self {
            state: ArmState::Disarmed,
            token,
            generation: 0,
            last_reject: 0,
            last_drop: DropReason::Reset as u8,
            keyed: None,
            confirmed: false,
            tokens,
            cal: Calibration::from_measured(measured),
            implemented: TX_IMPLEMENTED,
            measurement: false,
            inhibit: false,
            atu_latches: false,
        }
    }

    /// For host tests of the B10.2 order: a core as in a build before M4, record `tx` bit 1 = 0.
    #[cfg(test)]
    fn not_implemented(mut self) -> Self {
        self.implemented = false;
        self
    }

    /// Whether this is a measurement build (0105; cargo feature `measurement`).
    pub const MEASUREMENT_BUILD: bool = cfg!(feature = "measurement");

    /// Set or clear the operator's measurement flag (0105). Only a measurement build takes it;
    /// a release keeps it clear and returns false.
    pub fn set_measurement(&mut self, on: bool) -> bool {
        self.measurement = on && Self::MEASUREMENT_BUILD;
        self.measurement
    }

    /// The measurement flag is set (0105).
    pub fn measurement_active(&self) -> bool {
        self.measurement
    }

    /// 0127: an `RF_PATH_TEST` wrote the ATU latches. Until the next start every arm gets
    /// `NOT_CALIBRATED` and `ATU_STATE` reads 5 ([`Self::atu_params`] gives none). Measurement
    /// build only: a release has no `RF_PATH_TEST`.
    #[cfg(feature = "measurement")]
    pub fn atu_latches_written(&mut self) {
        self.atu_latches = true;
    }

    /// Whether the ATU latches were written since the start (0127).
    pub fn atu_latches_dirty(&self) -> bool {
        self.atu_latches
    }

    /// The calibration a key uses: the set's, or, in a measurement build with the flag set, the
    /// provisional one (0105 point 2: only the arm condition NOT_CALIBRATED changes).
    fn key_cal(&self) -> Option<&Calibration> {
        Self::cal_for(&self.cal, self.measurement)
    }

    /// [`Self::key_cal`] over the fields, so that a caller can borrow other fields alongside.
    fn cal_for(cal: &Option<Calibration>, measurement: bool) -> Option<&Calibration> {
        #[cfg(feature = "measurement")]
        if cal.is_none() && measurement {
            return Some(&PROVISIONAL);
        }
        let _ = measurement;
        cal.as_ref()
    }

    pub fn calibrated(&self) -> bool {
        self.cal.is_some()
    }

    /// The calibration from new measured values, at run time (M4 step 1; A1.12 item 3, 0115 (a)):
    /// the stored set was read at start or changed. Taken only while disarmed and unkeyed:
    /// `SET_CALIBRATION` is refused while armed or keyed (50) and in a session (57), so a change
    /// never meets an arm; if one does, nothing changes and the answer is false. A `Measured` that
    /// is not complete leaves the core uncalibrated, so every arm gets `NOT_CALIBRATED`.
    pub fn set_measured(&mut self, m: &Measured) -> bool {
        if self.state != ArmState::Disarmed || self.keyed.is_some() {
            return false;
        }
        self.cal = Calibration::from_measured(m);
        true
    }
    /// The ATU parameters of the calibration set (P-ATU-1); none in this build.
    pub fn atu_params(&self) -> Option<AtuParams> {
        if self.atu_latches {
            return None;
        }
        self.cal.as_ref().and_then(|c| c.atu)
    }
    /// The underrun time of the calibration set (B10.5; P-TIM-2); none in this build.
    pub fn underrun_ms(&self) -> Option<u32> {
        self.key_cal().map(|c| c.underrun_ms)
    }
    pub fn token(&self) -> u32 {
        self.token
    }
    pub fn state(&self) -> ArmState {
        self.state
    }
    pub fn keyed(&self) -> Option<Source> {
        self.keyed
    }

    /// `TX_ARM_STATE` (Table B8-2): [3:0] state, [15:8] last reject, [23:16] last drop,
    /// [31:24] generation.
    // Out of line: twelve callers each held a copy (the flash budget; with the T-B10-51 break-in fix).
    #[inline(never)]
    pub fn arm_state_reg(&self) -> u32 {
        // Table B8-2 [3:0]: 2 inhibited, "armed, but a limit inhibit is active so TX requests do
        // not key; entered from 1 when an inhibit starts, back to 1 when it lifts, no new
        // generation". The arm itself stays (state Armed): only the reported state differs.
        let state = if self.state == ArmState::Armed && self.inhibit { ArmState::Inhibited } else { self.state };
        (state as u32) | ((self.last_reject as u32) << 8) | ((self.last_drop as u32) << 16) | ((self.generation as u32) << 24)
    }

    /// Whether a limit inhibit stands (the key path after each sample; Table B8-2 state 2).
    pub fn set_inhibit(&mut self, on: bool) {
        self.inhibit = on;
    }

    /// Record `tx` bit 1, "TX implemented in this firmware" (B4.8).
    pub fn record_tx_bit1(&self) -> bool {
        self.implemented
    }

    /// Record `tx` bit 4, the transmit parameters of Annex P set (B4.8; 0035, 0036).
    pub fn record_tx_bit4(&self) -> bool {
        self.implemented && self.calibrated()
    }

    /// A write to `TX_ARM` from the owner (a non-owner gets `WRITE_STATUS` `NOT_OWNER` before
    /// this is called, B10.2 item 3).
    pub fn write_tx_arm(&mut self, value: u32, ctx: &ArmContext, rf: &mut impl RfActuator) -> ArmOutcome {
        if value == 0 {
            return if self.state == ArmState::Disarmed {
                ArmOutcome::Disarmed
            } else {
                self.drop(DropReason::HostDisarm, rf);
                ArmOutcome::Disarmed
            };
        }
        if value != self.token ^ ARM_MAGIC {
            return self.reject(Refusal::Arm(ArmReject::BadToken));
        }
        if self.state != ArmState::Disarmed {
            return ArmOutcome::NoOp;
        }
        let checks = [
            (!ctx.run, ArmReject::NotRunning),
            (!ctx.watchdog_ok, ArmReject::WatchdogDisabled),
            (ctx.in_fault, ArmReject::InFault),
            (ctx.inhibit, ArmReject::Inhibited),
            (ctx.ptt_bit, ArmReject::PttActive),
            (!ctx.level1_active, ArmReject::LevelNotActive),
            (ctx.maintenance, ArmReject::Maintenance),
            (!ctx.mode_class_declared, ArmReject::NoModeClass),
        ];
        for (fails, why) in checks {
            if fails {
                return self.reject(Refusal::Arm(why));
            }
        }
        if !self.implemented {
            return self.reject(Refusal::Arm(ArmReject::TxNotImplemented));
        }
        if self.key_cal().is_none() || self.atu_latches {
            return self.reject(Refusal::NotCalibrated);
        }
        self.state = ArmState::Armed;
        self.generation = self.generation.wrapping_add(1);
        self.last_reject = 0;
        self.confirmed = true;
        ArmOutcome::Armed
    }

    fn reject(&mut self, r: Refusal) -> ArmOutcome {
        self.last_reject = r.wire();
        ArmOutcome::Rejected(r)
    }

    /// A 0→1 edge of a TX request (A3.1a). A refused request is not latched: the caller needs a
    /// new edge (A3.1a, last paragraph).
    pub fn tx_request(&mut self, source: Source, ctx: &KeyContext) -> Result<KeyPermit<'_>, Refusal> {
        let Some(cal) = Self::cal_for(&self.cal, self.measurement).filter(|_| !self.atu_latches) else { return Err(Refusal::NotCalibrated) };
        if self.state != ArmState::Armed || !self.confirmed {
            return Err(Refusal::Arm(ArmReject::NotRunning));
        }
        if ctx.in_fault {
            return Err(Refusal::Arm(ArmReject::InFault));
        }
        if !ctx.freq_in_range || !ctx.rf_path_ready || !ctx.pa_enabled || ctx.keyed_by_other || ctx.encoding_mismatch {
            return Err(Refusal::Arm(ArmReject::Inhibited));
        }
        if !ctx.mode_class_declared {
            return Err(Refusal::Arm(ArmReject::NoModeClass));
        }
        if source == Source::Atu && cal.atu.is_none() {
            return Err(Refusal::NotCalibrated);
        }
        self.keyed = Some(source);
        // 0112 point 1: under the flag the provisional calibration has no bias of its own.
        let bias = if cal.provisional { ctx.set_bias.unwrap_or([0; 3]) } else { cal.bias_words };
        Ok(KeyPermit { source, _cal: cal, bias })
    }

    /// End of the current transmission (UNKEY-level actions keep the arm, Table A3-2).
    pub fn unkeyed(&mut self) {
        self.keyed = None;
    }

    /// A drop event of Table A3-1. While armed: unkey first, then disarm, then a new token and
    /// the reason (A3.2). While not armed: nothing changes (A3.2, "Drop events while not
    /// armed"). Returns true if `TX_ARM_STATE` and `TX_ARM_TOKEN` must be pushed.
    pub fn drop(&mut self, reason: DropReason, rf: &mut impl RfActuator) -> bool {
        // 0105 point 3: a session end and a fault entry clear the measurement flag (a reset does by
        // starting a new core); a host disarm, a C-3 change or a level change keeps it.
        if matches!(reason, DropReason::RunCleared | DropReason::Watchdog | DropReason::Takeover | DropReason::Reset | DropReason::Fault | DropReason::LinkDown | DropReason::SessionChanged | DropReason::Rediscovery) {
            self.measurement = false;
        }
        if self.state == ArmState::Disarmed {
            if self.keyed.is_some() {
                rf.unkey();
                self.keyed = None;
            }
            return false;
        }
        rf.unkey();
        self.keyed = None;
        self.state = ArmState::Disarmed;
        self.confirmed = false;
        self.token = self.tokens.next_token();
        self.last_drop = reason as u8;
        true
    }

    /// A takeover (A2.4 step 1): the drop of A3.2 while armed; while not armed too, as an
    /// exception to the rule for drop events while not armed: drop reason 4 `TAKEOVER` and a
    /// new token, so that an unarmed old owner learns it lost the radio (0022 §79).
    pub fn takeover(&mut self, rf: &mut impl RfActuator) {
        if !self.drop(DropReason::Takeover, rf) {
            self.token = self.tokens.next_token();
            self.last_drop = DropReason::Takeover as u8;
        }
    }

    /// Session end while not armed: a new token, pushed at the next session start (A3.2,
    /// exception for the session-ending events; T-A3-47).
    pub fn session_end(&mut self, rf: &mut impl RfActuator) {
        if self.state != ArmState::Disarmed {
            self.drop(DropReason::RunCleared, rf);
        } else {
            self.token = self.tokens.next_token();
        }
    }
}

/// `KEYED_TIMEOUT` write (B10.5): 100-500 ms accepted, others `BAD_VALUE`.
pub fn check_keyed_timeout(ms: u32) -> Result<u32, WriteReject> {
    if (100..=500).contains(&ms) { Ok(ms) } else { Err(WriteReject::BadValue) }
}

/// `TX_MODE_CLASS` write (B10.3): 1 SSB, 2 CW, 3 AM, 4 FM; 0 is not writable.
pub fn check_mode_class(v: u32) -> Result<u8, WriteReject> {
    if (1..=4).contains(&v) { Ok(v as u8) } else { Err(WriteReject::BadValue) }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The host tests of the radio-target M3 tests (PLAN 23), with these helpers: tx/tests/radio.rs.
    mod radio;
    // The host tests of the M4 tests (T-B10), the arm level: tx/tests/b10.rs.
    mod b10;

    #[derive(Default)]
    struct Rf {
        log: std::vec::Vec<&'static str>,
    }
    impl RfActuator for Rf {
        fn unkey(&mut self) {
            self.log.push("unkey");
        }
    }

    fn ok_ctx() -> ArmContext {
        ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }
    }
    fn key_ctx() -> KeyContext {
        KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() }
    }
    fn test_measured(atu: bool) -> Measured {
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
            atu: if atu { Some(AtuParams { time_limit_ms: 10_000 }) } else { None },
        }
    }

    #[test]
    fn the_calibration_follows_the_measured_values_at_run_time_only_while_disarmed_m4_step_1() {
        // At start the build's MEASURED (none): uncalibrated, bit 4 = 0, NOT_CALIBRATED.
        let mut c = TxCore::new(1, &MEASURED);
        assert!(!c.calibrated() && !c.record_tx_bit4());
        // The stored set completes it (record bit 4 then from the next session, B4.7).
        assert!(c.set_measured(&test_measured(false)));
        assert!(c.calibrated() && c.record_tx_bit4());
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut Rf::default()), ArmOutcome::Armed);
        // Armed: a change is not taken (the write is refused with 50 before this; belt and braces).
        assert!(!c.set_measured(&Measured::NONE));
        assert!(c.calibrated(), "unchanged while armed");
        // Disarmed: an incomplete set takes the calibration away, and the next arm is refused.
        assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut Rf::default()), ArmOutcome::Disarmed);
        assert!(c.set_measured(&Measured { underrun_ms: None, ..test_measured(false) }));
        assert!(!c.calibrated() && !c.record_tx_bit4());
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
        // Bit 4 needs bit 1 too.
        let mut b = TxCore::new(1, &MEASURED).not_implemented();
        assert!(b.set_measured(&test_measured(false)));
        assert!(!b.record_tx_bit4());
    }

    /// A calibrated core, armed; `atu`: with the ATU parameters.
    fn armed_core(atu: bool) -> TxCore {
        let mut c = TxCore::new(1, &test_measured(atu));
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut Rf::default()), ArmOutcome::Armed);
        c
    }

    #[test]
    fn the_key_edge_is_refused_in_order_and_never_latched_a3_1a() {
        // A3.1a at the edge: not armed, then in fault, then the inhibits (frequency, RF path,
        // PA enable, keyed by another, encoding), then no mode class; the ATU source without
        // its parameters NOT_CALIBRATED. A refused edge keys nothing and leaves no key behind.
        let mut c = TxCore::new(1, &test_measured(false));
        assert_eq!(c.tx_request(Source::Ptt, &key_ctx()).map(|_| ()), Err(Refusal::Arm(ArmReject::NotRunning)), "not armed");
        let mut c2 = TxCore::new(1, &MEASURED);
        assert_eq!(c2.tx_request(Source::Ptt, &key_ctx()).map(|_| ()), Err(Refusal::NotCalibrated), "this build: first of all");
        let v = c.token() ^ ARM_MAGIC;
        c.write_tx_arm(v, &ok_ctx(), &mut Rf::default());
        let inhibits: [fn(&mut KeyContext); 5] = [
            |k| k.freq_in_range = false,
            |k| k.rf_path_ready = false,
            |k| k.pa_enabled = false,
            |k| k.keyed_by_other = true,
            |k| k.encoding_mismatch = true,
        ];
        for (i, f) in inhibits.iter().enumerate() {
            let mut k = key_ctx();
            f(&mut k);
            assert_eq!(c.tx_request(Source::Ptt, &k).map(|_| ()), Err(Refusal::Arm(ArmReject::Inhibited)), "inhibit {i}");
            k.mode_class_declared = false;
            assert_eq!(c.tx_request(Source::Cwx, &k).map(|_| ()), Err(Refusal::Arm(ArmReject::Inhibited)), "inhibit {i} before no mode class");
            k.in_fault = true;
            assert_eq!(c.tx_request(Source::Ptt, &k).map(|_| ()), Err(Refusal::Arm(ArmReject::InFault)), "in fault before inhibit {i}");
            assert_eq!(c.keyed(), None, "not latched");
        }
        let no_class = KeyContext { mode_class_declared: false, ..key_ctx() };
        assert_eq!(c.tx_request(Source::Ptt, &no_class).map(|_| ()), Err(Refusal::Arm(ArmReject::NoModeClass)));
        assert_eq!(c.tx_request(Source::Atu, &key_ctx()).map(|_| ()), Err(Refusal::NotCalibrated), "ATU without P-ATU-1");
        assert_eq!(c.keyed(), None);
        assert_eq!(c.tx_request(Source::Ptt, &key_ctx()).map(|p| p.source), Ok(Source::Ptt));
        let mut a = armed_core(true);
        assert_eq!(a.tx_request(Source::Atu, &key_ctx()).map(|p| p.source), Ok(Source::Atu), "with P-ATU-1");
    }

    #[test]
    fn a_host_disarm_and_a_session_end_while_armed_unkey_drop_and_issue_a_new_token_a3_2() {
        // TX_ARM = 0 while armed: drop HOST_DISARM (unkey, disarmed, new token); while not
        // armed: nothing. A session end while armed and keyed: unkey, drop RUN_CLEARED, new
        // token; while not armed: a new token only, no unkey (T-A3-47).
        let mut c = armed_core(false);
        c.tx_request(Source::Ptt, &key_ctx()).unwrap();
        let (t0, mut rf) = (c.token(), Rf::default());
        assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
        assert_eq!((c.state(), c.keyed(), rf.log.as_slice()), (ArmState::Disarmed, None, &["unkey"][..]));
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, DropReason::HostDisarm as u32);
        assert_ne!(c.token(), t0);
        let t1 = c.token();
        assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
        assert_eq!((c.token(), rf.log.len()), (t1, 1), "not armed: nothing");

        let mut c = armed_core(false);
        c.tx_request(Source::Cwx, &key_ctx()).unwrap();
        let (t0, mut rf) = (c.token(), Rf::default());
        c.session_end(&mut rf);
        assert_eq!((c.state(), c.keyed(), rf.log.as_slice()), (ArmState::Disarmed, None, &["unkey"][..]));
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, DropReason::RunCleared as u32);
        assert_ne!(c.token(), t0);
        let t1 = c.token();
        c.session_end(&mut rf);
        assert_ne!(c.token(), t1, "not armed: a new token");
        assert_eq!(rf.log.len(), 1, "and no unkey");
        assert_eq!(c.tx_request(Source::Ptt, &key_ctx()).map(|_| ()), Err(Refusal::Arm(ArmReject::NotRunning)), "the next edge needs a new arm");
    }

    #[test]
    fn the_underrun_time_of_the_set_is_judged_at_its_bounds_p_tim_2() {
        // P-TIM-2: 2-500 ms. One below each bound leaves the set incomplete for TX.
        for (ms, ok) in [(0, false), (1, false), (2, true), (500, true), (501, false)] {
            let m = Measured { underrun_ms: Some(ms), ..test_measured(false) };
            assert_eq!(m.complete_for_tx(), ok, "{ms} ms");
        }
        assert!(!Measured { underrun_ms: None, ..test_measured(false) }.complete_for_tx());
    }

    #[test]
    fn this_build_is_not_calibrated() {
        assert!(!MEASURED.complete_for_tx());
        assert!(Calibration::from_measured(&MEASURED).is_none());
        let c = TxCore::new(1, &MEASURED);
        assert!(!c.calibrated());
        assert!(c.record_tx_bit1()); // r1.0 (0036)
        assert!(!c.record_tx_bit4());
    }

    #[test]
    fn every_tx_request_rejected_not_calibrated_t_b4_18() {
        let mut c = TxCore::new(7, &MEASURED);
        let mut rf = Rf::default();
        let v = c.token() ^ ARM_MAGIC;
        // All preconditions hold, the token is right: this build refuses with 12 (T-B10-03).
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::NotCalibrated));
        assert_eq!(c.state(), ArmState::Disarmed);
        assert_eq!((c.arm_state_reg() >> 8) & 0xFF, 12);
        // A precondition of B10.2 item 3 that fails comes before 12.
        let mut x = ok_ctx();
        x.mode_class_declared = false;
        assert_eq!(c.write_tx_arm(v, &x, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::NoModeClass)));
        // With bit 1 clear (a build before M4), 11 comes before 12, and bit 4 is 0.
        let mut b = TxCore::new(7, &test_measured(false)).not_implemented();
        let vb = b.token() ^ ARM_MAGIC;
        assert_eq!(b.write_tx_arm(vb, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::TxNotImplemented)));
        assert_eq!((b.arm_state_reg() >> 8) & 0xFF, 11);
        assert!(!b.record_tx_bit4());
        // T-B4-18: 11 precedes 12 with both failing (bit 1 clear and no complete set).
        let mut both = TxCore::new(7, &MEASURED).not_implemented();
        let vb = both.token() ^ ARM_MAGIC;
        assert_eq!(both.write_tx_arm(vb, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::TxNotImplemented)), "11 before 12");
        assert_eq!((both.arm_state_reg() >> 8) & 0xFF, 11);
        assert!(!both.record_tx_bit4());
        for s in [Source::Ptt, Source::Cwx, Source::Key, Source::Atu] {
            assert_eq!(c.tx_request(s, &key_ctx()).unwrap_err(), Refusal::NotCalibrated);
        }
        assert!(c.atu_params().is_none());
        assert!(c.keyed().is_none());
        assert!(rf.log.is_empty());
    }

    #[test]
    fn reset_state() {
        let c = TxCore::new(3, &MEASURED);
        let r = c.arm_state_reg();
        assert_eq!(r & 0xF, 0);
        assert_eq!((r >> 16) & 0xFF, DropReason::Reset as u32);
        assert_eq!(r >> 24, 0);
    }

    #[test]
    fn preconditions_in_order() {
        let mut c = TxCore::new(1, &test_measured(false));
        let mut rf = Rf::default();
        let v = c.token() ^ ARM_MAGIC;
        let mut x = ok_ctx();
        x.run = false;
        assert_eq!(c.write_tx_arm(v, &x, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::NotRunning)));
        let mut x = ok_ctx();
        x.watchdog_ok = false;
        assert_eq!(c.write_tx_arm(v, &x, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::WatchdogDisabled)));
        let mut x = ok_ctx();
        x.ptt_bit = true;
        assert_eq!(c.write_tx_arm(v, &x, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::PttActive)));
        let mut x = ok_ctx();
        x.mode_class_declared = false;
        assert_eq!(c.write_tx_arm(v, &x, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::NoModeClass)));
        assert_eq!(c.write_tx_arm(v ^ 1, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)));
    }

    #[test]
    fn calibrated_arm_key_and_drop_order() {
        let mut c = TxCore::new(1, &test_measured(false));
        let mut rf = Rf::default();
        let t0 = c.token();
        assert_eq!(c.write_tx_arm(t0 ^ ARM_MAGIC, &ok_ctx(), &mut rf), ArmOutcome::Armed);
        assert_eq!(c.arm_state_reg() >> 24, 1);
        assert_eq!(c.write_tx_arm(t0 ^ ARM_MAGIC, &ok_ctx(), &mut rf), ArmOutcome::NoOp);
        assert_eq!(c.arm_state_reg() >> 24, 1);
        let p = c.tx_request(Source::Ptt, &key_ctx()).unwrap();
        assert_eq!(p.source, Source::Ptt);
        assert_eq!(c.keyed(), Some(Source::Ptt));
        // ATU parameters missing: ATU_TUNE still NOT_CALIBRATED even when armed.
        assert!(c.atu_params().is_none());
        assert!(c.drop(DropReason::Takeover, &mut rf));
        assert_eq!(rf.log, ["unkey"]);
        assert_eq!(c.state(), ArmState::Disarmed);
        assert_ne!(c.token(), t0);
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, DropReason::Takeover as u32);
        // The old arm value no longer arms.
        assert_eq!(c.write_tx_arm(t0 ^ ARM_MAGIC, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)));
    }

    #[test]
    fn a_discovery_from_the_owner_drops_the_arm_with_rediscovery_unkey_first_b3_2() {
        // B3.2: a discovery from the owner's IP and port while armed is drop event 12
        // (REDISCOVERY, Table A3-1): unkey, disarm, a new token, reason 12; not armed, nothing.
        let mut c = armed_core(false);
        let mut rf = Rf::default();
        let t0 = c.token();
        assert!(c.tx_request(Source::Ptt, &key_ctx()).is_ok());
        assert!(c.drop(DropReason::Rediscovery, &mut rf));
        assert_eq!(rf.log, ["unkey"]);
        assert_eq!((c.state(), c.keyed()), (ArmState::Disarmed, None));
        assert_ne!(c.token(), t0);
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, 12);
        assert_eq!(DropReason::Rediscovery as u32, 12);
        let mut rf = Rf::default();
        assert!(!c.drop(DropReason::Rediscovery, &mut rf), "not armed: nothing to push");
        assert!(rf.log.is_empty());
    }

    #[test]
    fn every_freeze_rule_item_is_needed_p_sys_9_and_p_tim_2_included() {
        assert!(test_measured(false).complete_for_tx());
        let m = Measured { reset_ram_kept: None, ..test_measured(false) };
        assert!(!m.complete_for_tx() && Calibration::from_measured(&m).is_none(), "P-SYS-9 (0050)");
        let m = Measured { underrun_ms: None, ..test_measured(false) };
        assert!(!m.complete_for_tx(), "P-TIM-2");
        let m = Measured { underrun_ms: Some(501), ..test_measured(false) };
        assert!(!m.complete_for_tx(), "underrun time above KEYED_TIMEOUT's ceiling");
    }

    #[test]
    fn takeover_while_not_armed_reports_takeover_with_a_new_token_t_a2_16() {
        let mut c = TxCore::new(1, &MEASURED);
        let mut rf = Rf::default();
        let t0 = c.token();
        c.takeover(&mut rf);
        let r = c.arm_state_reg();
        assert_eq!((r & 0xF, (r >> 16) & 0xFF), (0, DropReason::Takeover as u32));
        assert_ne!(c.token(), t0);
        assert!(rf.log.is_empty(), "nothing was keyed");
        // While armed: the drop of A3.2, unkey first.
        let mut c = TxCore::new(1, &test_measured(false));
        let v = c.token() ^ ARM_MAGIC;
        c.write_tx_arm(v, &ok_ctx(), &mut rf);
        c.takeover(&mut rf);
        assert_eq!((c.state(), (c.arm_state_reg() >> 16) & 0xFF), (ArmState::Disarmed, 4));
        assert_eq!(rf.log, ["unkey"]);
    }

    #[test]
    fn drop_while_not_armed_changes_nothing() {
        let mut c = TxCore::new(1, &test_measured(false));
        let mut rf = Rf::default();
        let before = (c.token(), c.arm_state_reg());
        assert!(!c.drop(DropReason::Watchdog, &mut rf));
        assert_eq!((c.token(), c.arm_state_reg()), before);
        assert!(rf.log.is_empty());
    }

    #[test]
    fn tokens_never_forbidden_and_always_new() {
        for boot in [0u32, 1, 2, 0xFFFF_FFFF, 0x1234_5678] {
            let mut t = Tokens::new(boot);
            let mut prev = 0;
            for _ in 0..70_000 {
                let x = t.next_token();
                assert!(x != 0 && x != 0xFFFF_FFFF && x != ARM_MAGIC);
                assert_ne!(x, prev);
                prev = x;
            }
        }
        // The first token of one boot differs from the tokens of the boot before.
        let mut a = Tokens::new(41);
        let last_a = (0..100).map(|_| a.next_token()).last().unwrap();
        let mut b = Tokens::new(42);
        assert_ne!(b.next_token(), last_a);
    }

    #[test]
    fn a_boot_that_issued_few_tokens_is_not_repeated_by_the_next_boot_b10_2_item_5() {
        // The logic sweep of 3d730c04 (tx.rs:292, the high half's `&` as `|`): the boot counter
        // must take part in every token, so the next boot's first token never repeats the last
        // token of a boot that issued only one, two or a few (B10.2 item 5).
        for boot in [0u32, 41, 0x1234_5678, 0xFFFF_FFFE] {
            for issued in [1usize, 2, 3, 17] {
                let mut a = Tokens::new(boot);
                let last = (0..issued).map(|_| a.next_token()).last().unwrap();
                assert_ne!(Tokens::new(boot.wrapping_add(1)).next_token(), last, "boot {boot:#x}, {issued} token(s)");
            }
        }
    }

    #[test]
    fn the_boot_counters_half_keeps_the_next_boot_from_repeating_a_long_boots_last_token_b10_2_item_5() {
        // The measurement-feature logic sweep of e48fa6fb (tx.rs:292, the high half's mask `&` as
        // `|`): with the boot counter's half lost, boot 0's token after 0x79B9 tokens (K's low
        // half, ORed with the sequence) would equal boot 1's first token. The real high halves
        // differ (B10.2 item 5).
        let mut a = Tokens::new(0);
        let last = (0..0x79B9).map(|_| a.next_token()).last().unwrap();
        assert_ne!(Tokens::new(1).next_token(), last);
    }

    #[test]
    fn the_forbidden_values_are_skipped_where_the_generator_meets_them_b10_2_item_5() {
        // The logic sweep of 3d730c04 (tx.rs:294, each `&&` as `||`): for the boot counters whose
        // mixed high half makes a raw value give 0, 0xFFFFFFFF or ARM_MAGIC, the generator reaches
        // it within 2^16 + 1 tokens and must skip it.
        const K: u32 = 0x9E37_79B9;
        // K's inverse mod 2^32 (Newton's iteration; K is odd).
        let mut inv: u32 = K;
        for _ in 0..5 {
            inv = inv.wrapping_mul(2u32.wrapping_sub(K.wrapping_mul(inv)));
        }
        assert_eq!(K.wrapping_mul(inv), 1);
        for forbidden in [0u32, 0xFFFF_FFFF, ARM_MAGIC] {
            let raw = forbidden ^ 0x5A5A_0000;
            let boot = (raw & 0xFFFF_0000).wrapping_mul(inv);
            assert_eq!(boot.wrapping_mul(K) & 0xFFFF_0000, raw & 0xFFFF_0000);
            let mut t = Tokens::new(boot);
            let mut prev = 0;
            for _ in 0..=0x1_0001u32 {
                let x = t.next_token();
                assert!(x != 0 && x != 0xFFFF_FFFF && x != ARM_MAGIC, "boot {boot:#x}: {x:#x}");
                assert_ne!(x, prev);
                prev = x;
            }
        }
    }

    #[test]
    fn set_measurement_sets_the_flag_only_in_a_measurement_build_and_clears_it_0105() {
        // The measurement-feature logic sweep of e48fa6fb (tx.rs:372, `on && MEASUREMENT_BUILD` as
        // `||`): a release never takes the flag; a measurement build takes it and a write of 0
        // clears it again (0105).
        let mut tx = TxCore::new(1, &MEASURED);
        assert_eq!(tx.set_measurement(true), TxCore::MEASUREMENT_BUILD);
        assert_eq!(tx.measurement_active(), TxCore::MEASUREMENT_BUILD);
        assert!(!tx.set_measurement(false));
        assert!(!tx.measurement_active(), "cleared by a write of 0");
    }

    #[test]
    fn register_checks() {
        assert_eq!(check_keyed_timeout(99), Err(WriteReject::BadValue));
        assert_eq!(check_keyed_timeout(100), Ok(100));
        assert_eq!(check_keyed_timeout(500), Ok(500));
        assert_eq!(check_keyed_timeout(501), Err(WriteReject::BadValue));
        assert_eq!(check_mode_class(0), Err(WriteReject::BadValue));
        // Both ends of 1-4 (the boundary sweep of 3d730c04: tx.rs's range had no test at its ends).
        assert_eq!(check_mode_class(1), Ok(1));
        assert_eq!(check_mode_class(4), Ok(4));
        assert_eq!(check_mode_class(3), Ok(3));
        assert_eq!(check_mode_class(5), Err(WriteReject::BadValue));
    }

    #[test]
    fn a_release_build_ignores_the_measurement_flag_0105() {
        // A release never takes the flag: the arm stays NOT_CALIBRATED.
        if TxCore::MEASUREMENT_BUILD {
            return;
        }
        let mut c = TxCore::new(1, &MEASURED);
        assert!(!c.set_measurement(true));
        assert!(!c.measurement_active());
        let v = c.token() ^ ARM_MAGIC;
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        assert_eq!(c.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_measurement_build_arms_with_the_flag_only_and_every_session_end_or_fault_clears_it_0105() {
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        let mut c = TxCore::new(1, &MEASURED);
        // Without the flag: NOT_CALIBRATED, as a release.
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
        // With it: the arm is accepted; record tx bit 4 still says not calibrated.
        assert!(c.set_measurement(true));
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Armed);
        assert!(!c.calibrated(), "the flag is not a calibration (tx bit 4 = 0)");
        assert_eq!(c.underrun_ms(), Some(500), "the provisional underrun time");
        // Every other condition stays: no class declared, no arm.
        let mut d = TxCore::new(2, &MEASURED);
        d.set_measurement(true);
        let v = d.token() ^ ARM_MAGIC;
        assert_eq!(d.write_tx_arm(v, &ArmContext { mode_class_declared: false, ..a }, &mut Rf::default()), ArmOutcome::Rejected(Refusal::Arm(ArmReject::NoModeClass)));
        // A host disarm keeps the flag; a session end or a fault clears it, armed or not.
        c.drop(DropReason::HostDisarm, &mut Rf::default());
        assert!(c.measurement_active());
        for r in [DropReason::RunCleared, DropReason::Watchdog, DropReason::Takeover, DropReason::Fault, DropReason::LinkDown] {
            c.set_measurement(true);
            c.drop(r, &mut Rf::default());
            assert!(!c.measurement_active(), "{r:?}");
        }
        // A reset is a new core: no flag.
        assert!(!TxCore::new(3, &MEASURED).measurement_active());
    }

    #[test]
    fn the_bias_of_a_key_is_the_calibrations_and_a_release_never_uses_a_set_alone_0112() {
        // A complete calibration keys with its own P-PWR-5.
        let mut m = test_measured(false);
        m.bias_words = Some([11, 22, 33]);
        let mut c = TxCore::new(1, &m);
        let t = c.token();
        assert_eq!(c.write_tx_arm(t ^ ARM_MAGIC, &ok_ctx(), &mut Rf::default()), ArmOutcome::Armed);
        let ctx = KeyContext { set_bias: Some([1, 2, 3]), ..key_ctx() };
        assert_eq!(c.tx_request(Source::Ptt, &ctx).unwrap().bias(), [11, 22, 33], "not the stored set's");
        // 0112 point 4: without the measurement flag a set holding only P-PWR-5 changes nothing:
        // no calibration, every arm and key refused with NOT_CALIBRATED.
        let mut r = TxCore::new(2, &MEASURED);
        let t = r.token();
        assert_eq!(r.write_tx_arm(t ^ ARM_MAGIC, &ok_ctx(), &mut Rf::default()), ArmOutcome::Rejected(Refusal::NotCalibrated));
        assert_eq!(r.tx_request(Source::Ptt, &ctx).unwrap_err(), Refusal::NotCalibrated);
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_measurement_build_keys_with_the_stored_sets_p_pwr_5_under_the_flag_0112() {
        // 0112 point 1: with the flag set, the bias while keyed is P-PWR-5 of the stored set,
        // complete or not; with none in the set, 0.
        let mut c = TxCore::new(1, &MEASURED);
        assert!(c.set_measurement(true));
        let t = c.token();
        assert_eq!(c.write_tx_arm(t ^ ARM_MAGIC, &ok_ctx(), &mut Rf::default()), ArmOutcome::Armed);
        let with = KeyContext { set_bias: Some([100, 200, 300]), ..key_ctx() };
        assert_eq!(c.tx_request(Source::Ptt, &with).unwrap().bias(), [100, 200, 300]);
        c.unkeyed();
        assert_eq!(c.tx_request(Source::Ptt, &key_ctx()).unwrap().bias(), [0, 0, 0], "no P-PWR-5 in the set: 0");
        c.unkeyed();
        // Point 2: unkeyed there is no permit, so no bias; a session end clears the flag, and the
        // next key is NOT_CALIBRATED again.
        c.drop(DropReason::RunCleared, &mut Rf::default());
        assert!(!c.measurement_active());
        assert_eq!(c.tx_request(Source::Ptt, &with).unwrap_err(), Refusal::NotCalibrated);
    }
}
