// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Management writes (spec A1.6, A1.6a, A1.7, A1.9, A1.10, A1.12; Annex M) and the log ring.
//!
//! The server decides and answers; what touches the hardware it returns as [`Effect`]s, which
//! the board carries out: store writes before the reply is sent, network changes and resets after
//! it (A1.6: "a network change is applied after the reply is sent"; A1.9 commanded reset, step 3
//! before step 5). The update commands (`UPDATE_*`, `ROLLBACK`, A1.8) go to the context's
//! [`Updater`](super::Updater).

use g7250_safety::logring::{Entry, Ring, Words};
use super::{Addr, Ctx, Server};
use g7250_proto::mgmt::payload::{self, Config};
use g7250_proto::mgmt::{self, auth, Command, Request, Status};
use g7250_proto::netcfg;

/// Write session idle time (A1.10).
pub const WRITE_SESSION_MS: u64 = 60_000;
/// Built-in maximum continuous TX time, ms (0007 Resolved 3).
const BUILTIN_TX_TIME_MS: u32 = 300_000;
/// Built-in maximum power of band `i`, 0.1 W: the maximum power of its `tx_band` entry (0079;
/// B4.8), so 0 at 50 MHz until P-PWR-2. `None` for an index with no band.
fn builtin_band_power(i: usize) -> Option<u16> {
    crate::record::TX_BANDS.get(i).map(|b| b.2)
}

/// The configuration as `GET_CONFIG` and `SET_CONFIG` answer it (Table M-3, every item): the
/// stored items, and tag 8 for every `tx_band` the stored record does not tighten, with the
/// persistent value, which is then the built-in maximum of the capability record (A3.4 rule 1:
/// "equal to the built-in value unless tightened"; [`crate::record::TX_BANDS`], SSB/CW/FM). Only
/// the answer: the stored record keeps what was written. A record that does not decode is answered
/// as it is.
pub(super) fn config_reply(stored: &[u8], p: &mut [u8]) -> Option<usize> {
    let Ok(mut c) = Config::decode(stored) else {
        return (stored.len() <= p.len()).then(|| {
            p[..stored.len()].copy_from_slice(stored);
            stored.len()
        });
    };
    for (i, band) in crate::record::TX_BANDS.iter().enumerate() {
        if c.band_limit[i].is_none() {
            c.band_limit[i] = Some(band.2);
        }
    }
    // Tags 9 and 10 once the build holds S2 and T3 (0074; 0094 (b)): the stored value, else the
    // build's (S2 x 100, T3 in 0.1 degC); left out while it holds none.
    if let Some((s2, t3)) = crate::calset::build_s2_t3() {
        c.swr_s2_x100 = c.swr_s2_x100.or(Some((s2 / 10).min(u16::MAX as u32) as u16));
        c.pa_temp_t3 = c.pa_temp_t3.or(Some((t3.max(0) / 100).min(u16::MAX as i32) as u16));
    }
    c.encode(p)
}

/// The bands closed at 0 W (0084 (a)): bit *i* for `tx_band` entry *i* whose forward-power limit
/// in force is 0 W, from the built-in value (50 MHz until P-PWR-2, 0079) and the C-3 limit of the
/// configuration as the radio sees it (A1.6; C-3 lost gives 0 W on every band). A session write
/// of 0 returns to the persistent value (B8.6), so the session tier never closes a band. A
/// configuration that does not decode closes every band (u16::MAX, as `KeyPath::new` starts), the
/// same failure as `record::band_limits_mw`'s 0 W (fail closed; fw review F4, N4).
///
/// `flag` is the measurement flag in force (`KeyPath::measurement`): under it 50 MHz is not closed
/// for its built-in 0 W ([`closed_by_limits`]; 0128). A release build has no flag.
pub fn closed_bands(config: &[u8], flag: Option<(u32, u8)>) -> u16 {
    #[allow(unused_mut)]
    let mut m = closed_by_limits(config, flag);
    // 0123 (a): in a measurement build a band whose chain A TX low-pass bit is not confirmed
    // (check 0.7) is not keyable; closed with the 0 W bands (fw-m2's review of a485738).
    #[cfg(feature = "measurement")]
    {
        m |= crate::provisional_rf::closed_mask(&crate::provisional_rf::CHAIN_A_BIT);
    }
    m
}

/// The bands [`closed_bands`] closes for their power limits alone (0084 (a)). Under the
/// measurement flag (a measurement build only) the 50 MHz entry's built-in 0 W does not close it:
/// its limit is the flag's cap (0128 (a); [`measurement_band_cap`]); a stored C-3 limit of 0 does.
pub fn closed_by_limits(config: &[u8], flag: Option<(u32, u8)>) -> u16 {
    let Ok(c) = Config::decode(config) else {
        return u16::MAX;
    };
    let mut m = 0;
    for (i, band) in crate::record::TX_BANDS.iter().enumerate() {
        let stored = c.band_limit[i];
        let builtin_closes = band.2 == 0 && !measurement_opens(i, flag);
        if builtin_closes || stored == Some(0) {
            m |= 1 << i;
        }
    }
    m
}

/// The `tx_band` entry of 50 MHz (Table A3-0; record `tx_band` range 10).
#[cfg_attr(not(feature = "measurement"), allow(dead_code))]
const BAND_50_MHZ: usize = 9;

/// Whether the measurement flag `flag` sets aside `tx_band` entry `band`'s built-in maximum for
/// the flag's cap (0128 (a)): 50 MHz, under the flag, in a measurement build. Never in a release.
#[allow(unused_variables)]
pub(crate) fn measurement_opens(band: usize, flag: Option<(u32, u8)>) -> bool {
    #[cfg(feature = "measurement")]
    return band == BAND_50_MHZ && flag.is_some_and(|(cap, _)| cap != 0);
    #[cfg(not(feature = "measurement"))]
    false
}

/// What `measurement::sync` (board) does to bring the TX core, the key path and the server in line
/// (0105 point 3; Annex P: the flag is cleared at every session end and fault entry).
#[cfg(feature = "measurement")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagSync {
    /// All agree.
    Keep,
    /// The TX core dropped the flag (a session end or a fault entry): clear the server's and the
    /// key path's too, so the server's cap cannot set it again.
    Clear,
    /// The server's flag changed by command: set (or clear) it in the TX core and the key path.
    Set(Option<(u32, u8)>),
}

/// The decision of `measurement::sync` from the key path's flag, the TX core's and the server's,
/// and whether a `SET_MEASUREMENT_FLAG` was accepted since the last sync
/// (`Server::take_measurement_command`). A command is applied as the server holds it: its reply
/// said so, even when a session end dropped the old flag earlier in the same pass (fw-m2's review
/// of f906676). Otherwise the key path keeps its flag over a session end
/// (`KeyPath::session_end`), so a flag it holds that the TX core no longer does was dropped.
#[cfg(feature = "measurement")]
pub fn flag_sync(key: Option<(u32, u8)>, tx_active: bool, server: Option<(u32, u8)>, command: bool) -> FlagSync {
    if command {
        FlagSync::Set(server)
    } else if key.is_some() && !tx_active {
        FlagSync::Clear
    } else if server == key {
        FlagSync::Keep
    } else {
        FlagSync::Set(server)
    }
}

/// The first measurement cap after a start is at most this (0105 point 4): 5 W PEP.
#[cfg(feature = "measurement")]
pub const MEASUREMENT_FIRST_CAP_MW: u32 = 5_000;

/// The first drive cap after a start is at most this (0105 as amended, spec/draft a321d95): 25 of
/// 255, about 10 % of full scale; a later setting between sessions may raise it to 255.
#[cfg(feature = "measurement")]
pub const MEASUREMENT_FIRST_DRIVE_CAP: u8 = 25;

/// The drive in force under the measurement flag (0105, a321d95): the lowest of the host's byte
/// 345, the drive `REDUCE` leaves (0086) and the flag's drive cap. With P-PWR-1 in the stored set
/// the drive cap no longer applies (the power cap then acts through the drive map, 0085).
#[cfg(feature = "measurement")]
pub fn measurement_drive(host: u8, reduced: u8, drive_cap: u8, p_pwr_1_in_set: bool) -> u8 {
    let d = host.min(reduced);
    if p_pwr_1_in_set { d } else { d.min(drive_cap) }
}

/// The highest `tx_band` maximum, mW PEP (Table A3-0; record `tx_band`, 0.1 W): no measurement cap
/// may exceed it (0105 point 4).
#[cfg(feature = "measurement")]
pub fn highest_band_max_mw() -> u32 {
    crate::record::TX_BANDS.iter().map(|b| b.2 as u32 * 100).max().unwrap_or(0)
}

/// The measurement cap in force on `tx_band` entry `band` (0105): the lower of the cap and that
/// band's maximum; at 50 MHz the cap itself, not the lower of the cap and its 0 W maximum (0128
/// (a), until P-PWR-2). It acts as a persistent C-3 power limit.
#[cfg(feature = "measurement")]
pub fn measurement_band_cap(cap_mw: u32, band: usize) -> u32 {
    if band == BAND_50_MHZ {
        return cap_mw;
    }
    crate::record::TX_BANDS.get(band).map_or(0, |b| cap_mw.min(b.2 as u32 * 100))
}

/// The forward-power limits the key path holds, mW PEP per `tx_band` entry
/// (`KeyPath::set_band_limits`): the persistent limits ([`crate::record::band_limits_mw`]) and, in
/// a measurement build under the flag `Some((power cap, drive cap))`, the power cap as a
/// persistent C-3 power limit on every band ([`measurement_band_cap`]; 0105 item 4). Every setting
/// of the key path's limits goes through here with the flag in force, so a configuration write
/// under the flag keeps the cap (crates/layout/tests/forbidden.rs). A release build has no flag.
pub fn key_band_limits(config: &[u8], flag: Option<(u32, u8)>) -> [u32; crate::record::TX_BANDS.len()] {
    #[allow(unused_mut)]
    let mut l = crate::record::band_limits_mw(config);
    #[cfg(feature = "measurement")]
    if let Some((cap, _)) = flag {
        let c3 = Config::decode(config).ok();
        for (i, x) in l.iter_mut().enumerate() {
            *x = if measurement_opens(i, flag) {
                // 0128 (a): the flag's cap, under a stored C-3 limit if there is one; 0 W for a
                // configuration that does not decode (fail closed, as band_limits_mw).
                c3.as_ref().map_or(0, |c| c.band_limit[i].map_or(cap, |v| cap.min(v as u32 * 100)))
            } else {
                (*x).min(measurement_band_cap(cap, i))
            };
        }
    }
    #[cfg(not(feature = "measurement"))]
    let _ = flag;
    l
}

/// The request holds a C-3 item (A1.6 C-3: tags 7 to 10).
fn has_c3(c: &Config) -> bool {
    c.max_tx_time_ms.is_some() || c.band_limit.iter().any(|l| l.is_some()) || c.swr_s2_x100.is_some() || c.pa_temp_t3.is_some()
}

/// A `SET_CONFIG` that drops the arm itself (A1.9; B2.3 "Flash work"; 0126), decided from the
/// decoded request before any write: a C-3 item, changed or not, or a C-1 change of the radio's
/// address or netmask ([`address_in_use_changes`]). A gateway alone does not drop it. The third
/// case, a C-7 allow-list that closes a TCI connection of the arm holder or of a keying client,
/// needs level 2 (after G6); this build has no TCI connection, so a C-7 list closes none.
fn drops_arm(new: &Config, cur: &Config, own: ([u8; 4], [u8; 4])) -> bool {
    has_c3(new) || address_in_use_changes(new, cur, own)
}

/// The address or netmask in use after the request differs from the one in use now (A1.9; 0126
/// answer): the request ends in static mode with an address or netmask other than `own`. A change
/// into DHCP mode is none in itself (A1.11 "Change into DHCP mode while running", 0082: the radio
/// keeps the address it holds; a lease later is an A1.11a change), nor is static with the address
/// and netmask in use. Only a request with a C-1 address, mode or netmask item can change it.
fn address_in_use_changes(new: &Config, cur: &Config, own: ([u8; 4], [u8; 4])) -> bool {
    if new.address_mode.is_none() && new.address.is_none() && new.netmask.is_none() {
        return false;
    }
    let static_mode = new.address_mode.or(cur.address_mode) == Some(1);
    static_mode && (new.address.or(cur.address), new.netmask.or(cur.netmask)) != (Some(own.0), Some(own.1))
}

/// The request holds every C-3 item: the TX time, the power limit of every band, S2 and T3.
fn every_c3(c: &Config) -> bool {
    c.max_tx_time_ms.is_some() && c.band_limit[..crate::record::TX_BANDS.len()].iter().all(|l| l.is_some()) && c.swr_s2_x100.is_some() && c.pa_temp_t3.is_some()
}

/// What the board must do after a request.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // no heap in this no_std firmware: no Box; the size is accepted
pub enum Effect {
    /// Unkey and drop the arm (`MAINTENANCE`, Table A3-1 event 11) before any flash work of this
    /// request: a `SET_CONFIG` while armed (A1.6; B2.3 "Flash work", 0055). First in the list.
    DisarmForMaintenance,
    /// Unkey and drop the arm (`SESSION_CHANGED`, Table A3-1 event 9) before any flash work: a
    /// `SET_CONFIG` while armed that changes the radio's address or netmask (A1.6 C-1; T-A1-30).
    /// First in the list, in place of [`Effect::DisarmForMaintenance`].
    DisarmForAddressChange,
    /// Store the secret (before the reply).
    SetSecret([u8; 32]),
    /// Store the configuration, the full Table M-3 TLV list (before the reply); `true` if the
    /// request held a C-3 item, which is then written by a compaction (A1.6 C-3; 0072 point 1).
    SetConfig(heapless::Vec<u8, 256>, bool),
    /// Apply the stored network items (C-1) after the reply.
    ApplyNetwork,
    /// Store the calibration set (`SET_CALIBRATION` payload, before the reply).
    SetCalibration(heapless::Vec<u8, 1024>),
    ClearCalibration,
    /// Commanded reset after the reply (A1.9).
    Restart(Reason),
    /// Set (power cap in mW PEP, drive cap 0-255) or clear (0, 0) the measurement flag (0105,
    /// a321d95; measurement builds only).
    #[cfg(feature = "measurement")]
    MeasurementFlag(u32, u8),
    /// Factory reset (Table A1-4) between steps 4 and 5 of the commanded reset, then the reset.
    FactoryReset,
    /// `UPDATE_BEGIN` accepted: the P2 session ends, streams stop, arms are refused with
    /// `MAINTENANCE` until a restart (A1.8; 0022 §10).
    UpdateStarted,
}

/// A slot in a log line is named by its letter (A1.8 "Log names"; 0067).
fn slot_letter(code: u8) -> char {
    if code == 1 { 'A' } else { 'B' }
}

/// Why the firmware resets (A1.7 "The reason before a commanded reset"; 0068 point 3): the last
/// entry of the run, written after the unkey and RF gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Restart,
    FactoryReset,
    /// `UPDATE_ACTIVATE`: the slot (1 A, 2 B) and version that start as the trial.
    Activated { slot: u8, version: u32 },
    /// `ROLLBACK`: the line of A1.8 "`ROLLBACK`".
    Rollback(super::Rollback),
    UpdateAbandoned,
    TrialUnconfirmed,
}

impl Reason {
    /// Write the reason entry.
    pub fn log<W: Words>(self, r: &mut Ring<W>, uptime_ms: u32) {
        match self {
            Reason::Restart => r.log(uptime_ms, format_args!("restart: restart")),
            Reason::FactoryReset => r.log(uptime_ms, format_args!("restart: factory-reset")),
            Reason::Activated { slot, version: v } => {
                r.log(uptime_ms, format_args!("restart: update-activated slot {} {}.{}.{}", slot_letter(slot), v >> 24, (v >> 16) & 0xFF, v & 0xFFFF));
            }
            Reason::Rollback(super::Rollback { from: (f, fv), to: (t, tv) }) => r.log(
                uptime_ms,
                format_args!(
                    "rollback commanded: slot {} {}.{}.{} to slot {} {}.{}.{}",
                    slot_letter(f),
                    fv >> 24,
                    (fv >> 16) & 0xFF,
                    fv & 0xFFFF,
                    slot_letter(t),
                    tv >> 24,
                    (tv >> 16) & 0xFF,
                    tv & 0xFFFF
                ),
            ),
            Reason::UpdateAbandoned => r.log(uptime_ms, format_args!("restart: update-abandoned")),
            Reason::TrialUnconfirmed => r.log(uptime_ms, format_args!("restart: trial-unconfirmed")),
        }
    }
}

/// The log (A1.7), on the ring kept over a reset (g7250_safety::logring; 0068).
pub struct Log<W>(pub Ring<W>);

impl<W: Words> Log<W> {
    /// One log entry (A1.7). Out of line (flash headroom, openg7250's saving 5): about 90
    /// callers, each inlined copy the ring's write path; one copy now, the same entry and text.
    #[inline(never)]
    pub fn push(&mut self, uptime_ms: u64, args: core::fmt::Arguments<'_>) {
        self.0.log(uptime_ms as u32, args);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Entries in sequence order from `first`, or from the oldest kept if that is newer.
    fn from(&self, first: u32) -> impl Iterator<Item = Entry> + '_ {
        let (oldest, next) = self.0.range();
        (first.max(oldest)..next).filter_map(|q| self.0.entry(q))
    }
}

fn ip(a: [u8; 4]) -> (u8, u8, u8, u8) {
    (a[0], a[1], a[2], a[3])
}

impl<W: Words> Server<W> {
    /// One effect for the board to carry out after the request (13 places; full, it is dropped,
    /// as each place did). Out of line: each `push` was its own copy (the flash budget; paired
    /// with 0152 (a) and (b1), openg7250's (a) on f3857a77).
    #[inline(never)]
    fn effect(&mut self, e: Effect) {
        let _ = self.effects.push(e);
    }

    /// `READ_LOG` (Table M-1): as many entries as fit in a reply.
    pub(super) fn read_log(&mut self, req: &[u8], p: &mut [u8]) -> (Status, usize) {
        let Some(first) = req.get(..4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) else {
            return (Status::Malformed, 0);
        };
        let room = (mgmt::MAX_REPLY - mgmt::HEADER_LEN).min(p.len());
        let mut at = 0;
        for l in self.log.from(first) {
            let e = payload::LogEntry { seq: l.seq, uptime_ms: l.uptime_ms, text: l.text() };
            if at + e.encoded_len() > room {
                // Entries after this page exist at the time of the reply: flag bit 1 ("more
                // blocks follow"); the follower asks again from the next sequence number (A1.7;
                // 0074 point 6).
                self.more = true;
                break;
            }
            at += e.encode(&mut p[at..]).unwrap_or(0);
        }
        (Status::Ok, at)
    }

    /// `UPDATE_BLOCK` or `UPDATE_VERIFY` made room in the store (0067 addendum).
    fn note_room(&mut self, now: u64, ctx: &mut Ctx<'_>) {
        if ctx.update.room_made() {
            self.log.push(now, format_args!("store: room made (update)"));
        }
    }

    /// `SET_MEASUREMENT_FLAG` (0105 as amended, spec/draft a321d95; a measurement build only, the
    /// release answer is in `handle`): the power cap (u32, mW PEP; 0 clears the flag), then the
    /// drive cap (u8). 57 during a P2 session, 50 while armed or keyed; 48, changing nothing, for
    /// a first setting since the start above 5 W or above drive 25, or a power cap above the
    /// highest band maximum. Reply: both caps in force (0, 0 with no flag). Logged with the source
    /// and both caps.
    #[cfg(feature = "measurement")]
    pub(super) fn set_measurement_flag(&mut self, src: Addr, payload: &[u8], ctx: &mut Ctx<'_>, p: &mut [u8]) -> (Status, usize) {
        let now = ctx.now_ms;
        let (a, b, c, d) = ip(src.0);
        let Ok([c0, c1, c2, c3, drive]) = <[u8; 5]>::try_from(payload) else { return (Status::Malformed, 0) };
        let cap = u32::from_be_bytes([c0, c1, c2, c3]);
        if ctx.p2_session {
            return (Status::P2SessionRuns, 0);
        }
        if ctx.armed {
            return (Status::Armed, 0);
        }
        let first = !self.measurement_set_once;
        if cap > highest_band_max_mw() || (first && cap != 0 && (cap > MEASUREMENT_FIRST_CAP_MW || drive > MEASUREMENT_FIRST_DRIVE_CAP)) {
            return (Status::InvalidConfig, 0);
        }
        // The log text, like this whole handler, is in a measurement build's image only (feature
        // `measurement`, which the app's turns on; board check-no-test-text.py FORBID).
        if cap == 0 {
            self.log.push(now, format_args!("measurement flag cleared by {a}.{b}.{c}.{d}:{}", src.1));
        } else {
            self.log.push(now, format_args!("measurement flag set: cap {cap} mW, drive cap {drive} by {a}.{b}.{c}.{d}:{}", src.1));
        }
        if cap != 0 {
            self.measurement_set_once = true;
        }
        // For measurement::sync: this command's flag, not a drop earlier in the pass.
        self.measurement_command = true;
        // Clearing clears both caps.
        let drive = if cap == 0 { 0 } else { drive };
        self.measurement_cap = cap;
        self.measurement_drive_cap = drive;
        self.effect(Effect::MeasurementFlag(cap, drive));
        p[..4].copy_from_slice(&cap.to_be_bytes());
        p[4] = drive;
        (Status::Ok, 5)
    }

    /// `RF_PATH_TEST` (0125 (a), 0127 (a); Table A1-2, Annex M, Annex P "Measurement build"):
    /// after the framing group (17: a payload other than 2 or 5 bytes) and authentication, in the
    /// precedence of Table A1-3: 58 during an update, 57 while a P2 session runs, 50 while armed
    /// or keyed; then 48 while the measurement flag is set, while a fault holds (SAFETY_STATE 1;
    /// spec 6e087db), with a T/R state other than 0 or 1,
    /// or with a T/R state other than 0 in the 5-byte form; all before any write. A 2-byte command
    /// with frame 0 and T/R state 0 ends the test state; a 5-byte one is always a test state and
    /// writes the ATU latches PD13, PG2, PG5 after chain A, and from then until the next start
    /// the board refuses every arm (`atu_latches_written`). Each test state is logged (A1.7), at
    /// its start and at each change of frame, T/R state or latch values, not at a renewal with
    /// the same bytes (spec 311fc28), as
    /// "rf-path test: frame 0x<hh> tr <t> source <address>:<port>"; the 5-byte form's is followed
    /// by the entry "rf-path test latches 0x<hh> 0x<hh> 0x<hh>" (PD13, PG2, PG5: one line would
    /// not fit a log entry's 72 bytes); the end has no line (spec c54361a, f9a9650a). The reply is the
    /// uptime, µs, at which the outputs changed (u64). A repeat answered from the stored reply
    /// (A1.4) does not come here: it drives nothing and does not restart the 2 s.
    #[cfg(feature = "measurement")]
    pub(super) fn rf_path_test(&mut self, src: Addr, payload: &[u8], ctx: &mut Ctx<'_>, p: &mut [u8]) -> (Status, usize) {
        let now = ctx.now_ms;
        let (frame, tr, latches) = match *payload {
            [frame, tr] => (frame, tr, None),
            [frame, tr, pd13, pg2, pg5] => (frame, tr, Some([pd13, pg2, pg5])),
            _ => return (Status::Malformed, 0),
        };
        if ctx.update.in_progress() {
            return (Status::UpdateInProgress, 0);
        }
        if ctx.p2_session {
            return (Status::P2SessionRuns, 0);
        }
        if ctx.armed {
            return (Status::Armed, 0);
        }
        if self.measurement_cap != 0 || ctx.in_fault || tr > 1 || (latches.is_some() && tr != 0) {
            return (Status::InvalidConfig, 0);
        }
        let Some(out) = ctx.rf_path.as_deref_mut() else { return (Status::UnknownCommand, 0) };
        let (a, b, c, d) = ip(src.0);
        // A renewal: the same bytes while the test state stands. It drives again and restarts
        // the 2 s, but is not logged (311fc28).
        let renewal = self.rf_path_state.current() == Some((frame, tr == 1, latches));
        let t = self.rf_path_state.request(frame, tr == 1, latches, now, out);
        // A 2-byte end (frame 0, T/R 0) is no test state: no line.
        let starts = latches.is_some() || frame != 0 || tr != 0;
        if starts && !renewal {
            self.log.push(now, format_args!("rf-path test: frame 0x{frame:02x} tr {tr} source {a}.{b}.{c}.{d}:{}", src.1));
            if let Some([l0, l1, l2]) = latches {
                self.log.push(now, format_args!("rf-path test latches 0x{l0:02x} 0x{l1:02x} 0x{l2:02x}"));
            }
        }
        self.atu_latches |= latches.is_some();
        p[..8].copy_from_slice(&t.to_be_bytes());
        (Status::Ok, 8)
    }

    /// `SET_FIRST_SECRET` (A1.10): only in the one-time window while no secret is set.
    pub(super) fn set_first_secret(&mut self, src: Addr, payload: &[u8], ctx: &mut Ctx<'_>) -> (Status, usize) {
        let now = ctx.now_ms;
        let open = self.window(now, ctx.secret.is_some()).0;
        if !open {
            return (Status::FirstSecretClosed, 0);
        }
        // Table A1-3 order: 36 (above), 17, then 50.
        let Ok(secret) = <[u8; 32]>::try_from(payload) else { return (Status::Malformed, 0) };
        // No flash work while TX is armed or keyed (B2.3 "Flash work"; 0055; Table A1-2).
        if ctx.armed {
            return (Status::Armed, 0);
        }
        self.window_used = true;
        self.effect(Effect::SetSecret(secret));
        let (a, b, c, d) = ip(src.0);
        self.log.push(now, format_args!("first secret set by {a}.{b}.{c}.{d}:{}", src.1));
        (Status::Ok, 0)
    }

    /// An authenticated request whose HMAC verified.
    pub(super) fn write(&mut self, src: Addr, cmd: Command, req: &Request<'_>, ctx: &mut Ctx<'_>, p: &mut [u8]) -> (Status, usize) {
        let now = ctx.now_ms;
        // One commanded reset at a time (A1.9): RESTART gets 1, the others 35.
        if self.reset_pending {
            match cmd {
                Command::Restart => return (Status::InProgress, 0),
                Command::FactoryReset | Command::UpdateActivate | Command::Rollback | Command::UpdateBegin => return (Status::Busy, 0),
                _ => {}
            }
        }
        // Write session (A1.10): one holder; RESTART is exempt and neither opens nor refreshes it.
        if cmd != Command::Restart {
            if let Some((h, t)) = self.writer
                && h != src && now.saturating_sub(t) < WRITE_SESSION_MS {
                    return (Status::Busy, 0);
                }
            self.writer = Some((src, now));
            self.writer_executing = true;
        }
        let (a, b, c, d) = ip(src.0);
        match cmd {
            Command::EndWriteSession => {
                self.writer = None;
                (Status::Ok, 0)
            }
            Command::ChangeSecret => {
                let (Some(old), Ok(v)) = (ctx.secret, <[u8; 32]>::try_from(req.payload)) else { return (Status::Malformed, 0) };
                // No flash work while TX is armed or keyed (B2.3 "Flash work"; 0055; Table
                // A1-2), after 17 (Table A1-3 order).
                if ctx.armed {
                    return (Status::Armed, 0);
                }
                let new = auth::change_secret_mask(old, &self.used_challenge, &v);
                self.effect(Effect::SetSecret(new));
                self.log.push(now, format_args!("secret changed by {a}.{b}.{c}.{d}:{}", src.1));
                (Status::Ok, 0)
            }
            Command::SetConfig => self.set_config(src, req.payload, ctx, p),
            Command::ClearLog => {
                self.log.clear();
                self.log.push(now, format_args!("log cleared by {a}.{b}.{c}.{d}:{}", src.1));
                (Status::Ok, 0)
            }
            Command::Restart => {
                self.reset_pending = true;
                self.effect(Effect::Restart(Reason::Restart));
                self.log.push(now, format_args!("RESTART by {a}.{b}.{c}.{d}:{}", src.1));
                (Status::Ok, 0)
            }
            Command::FactoryReset => {
                self.reset_pending = true;
                self.effect(Effect::FactoryReset);
                self.log.push(now, format_args!("FACTORY_RESET by {a}.{b}.{c}.{d}:{}", src.1));
                (Status::Ok, 0)
            }
            Command::SwitchLevel if ctx.update.in_progress() => (Status::UpdateInProgress, 0), // T-A1-31
            // One byte (checked as structure, 0056); its value: 1, 2 (only after G6, 0011), else 48.
            Command::SwitchLevel => match payload::parse_switch_level(req.payload) {
                Ok(1) => (Status::Ok, 0),
                Ok(_) => (Status::NotSupported, 0),
                Err(_) => (Status::InvalidConfig, 0),
            },
            #[cfg(feature = "measurement")]
            Command::SetMeasurementFlag => self.set_measurement_flag(src, req.payload, ctx, p),
            #[cfg(feature = "measurement")]
            Command::RfPathTest => self.rf_path_test(src, req.payload, ctx, p),
            Command::SetCalibration | Command::ClearCalibration => {
                // Structure (17) is checked before authentication (0056). Then, in the Table
                // A1-3 order, 58, 57, 50, and the values (48: an id outside Annex P, A1.12).
                if ctx.update.in_progress() {
                    return (Status::UpdateInProgress, 0);
                }
                if ctx.p2_session {
                    return (Status::P2SessionRuns, 0);
                }
                if ctx.armed {
                    return (Status::Armed, 0);
                }
                if cmd == Command::ClearCalibration {
                    self.effect(Effect::ClearCalibration);
                    self.log.push(now, format_args!("calibration cleared by {a}.{b}.{c}.{d}:{}", src.1));
                    return (Status::Ok, 0);
                }
                let known = payload::parse_set_calibration(req.payload)
                    .map(|h| payload::calibration_entries(h.entries).all(|e| e.is_ok_and(|(id, _)| payload::PARAMETER_IDS.iter().any(|k| k.as_bytes() == id))))
                    .unwrap_or(false);
                if !known {
                    return (Status::InvalidConfig, 0);
                }
                // A value that does not decode: 48 (A1.12 item 1). P-RX-2 has its encoding in
                // Table P-1 (0060).
                // 0094 (b): a set holds unit values only; a board value or a "—" id is
                // built in or settled by the spec, never written over the network (48). P-SEN-1 as
                // 0095 proposes it (Table P-1 (formerly P-2)); the unit values of Table P-1 (formerly P-4) by their encodings there
                // (0106). P-PWR-2 is a board value (0094 item 3), so a set never holds it.
                let bad = |h: payload::CalibrationHead<'_>| !crate::calset::accepted(h.entries);
                if payload::parse_set_calibration(req.payload).is_ok_and(bad) {
                    return (Status::InvalidConfig, 0);
                }
                // A P-RX-2 candidate (T-B6-28 route; 0060): only a test build takes it, and only
                // as P-RX-2 alone; it never becomes the stored set (the board keeps it in RAM).
                let candidate = crate::calset::is_candidate(req.payload);
                if candidate && !(ctx.prx2_candidates && crate::calset::candidate(req.payload).is_some()) {
                    return (Status::InvalidConfig, 0);
                }
                let mut v = heapless::Vec::new();
                let _ = v.extend_from_slice(req.payload);
                self.effect(Effect::SetCalibration(v));
                // In a product build a candidate never gets here (the app sets prx2_candidates
                // from the feature), and without the feature the test text is not compiled in
                // (board check-no-test-text.py, run by build.sh).
                #[cfg(feature = "prx2-candidate")]
                if candidate {
                    self.log.push(now, format_args!("TEST P-RX-2 candidate taken from {a}.{b}.{c}.{d}:{} (RAM only, not stored)", src.1));
                } else {
                    self.log.push(now, format_args!("calibration set by {a}.{b}.{c}.{d}:{}", src.1));
                }
                #[cfg(not(feature = "prx2-candidate"))]
                self.log.push(now, format_args!("calibration set by {a}.{b}.{c}.{d}:{}", src.1));
                // Reply (Table M-1): set id (SHA-256 of the set), TX calibrated: record `tx` bit 4
                // as this set gives it from the next session (A1.12 item 3; M4 step 1), from the
                // same Measured the TX core takes (p2.rs calibration_changed), so the reply, the
                // record and IDENTIFY tag 20 cannot differ. This build holds no part of the
                // freeze rule, so 0 whatever the set holds.
                p[..32].copy_from_slice(&auth::sha256(req.payload));
                p[32] = crate::calset::measured_of_set(req.payload).complete_for_tx() as u8;
                (Status::Ok, 33)
            }
            Command::UpdateBegin
            | Command::UpdateBlock
            | Command::UpdateVerify
            | Command::UpdateActivate
            | Command::UpdateAbort
            | Command::Rollback
            | Command::ReturnToStock
            | Command::EnterVendorRecovery => {
                // During another firmware update: 58 for the commands that would hand the radio
                // to another image (RETURN_TO_STOCK, ENTER_VENDOR_RECOVERY, a foreign
                // UPDATE_BEGIN), before 50 (Table A1-3 order; A1.8a item 6; Table A1-2 rows
                // 0x0050, 0x0051; T-A1-52). An UPDATE_BEGIN of this firmware during a transfer
                // resumes or restarts it (A1.8 U-3).
                let foreign_begin = cmd == Command::UpdateBegin && payload::parse_update_begin(req.payload).is_ok_and(|(f, _)| f & payload::BEGIN_FOREIGN != 0);
                if (foreign_begin || matches!(cmd, Command::ReturnToStock | Command::EnterVendorRecovery)) && ctx.update.in_progress() {
                    return (Status::UpdateInProgress, 0);
                }
                if ctx.armed {
                    return (Status::Armed, 0);
                }
                self.update_command(src, cmd, req.payload, ctx, p)
            }
            _ => (Status::NotSupported, 0),
        }
    }

    /// The update commands (A1.8; Table M-1), unarmed.
    fn update_command(&mut self, src: Addr, cmd: Command, payload: &[u8], ctx: &mut Ctx<'_>, p: &mut [u8]) -> (Status, usize) {
        let now = ctx.now_ms;
        let (a, b, c, d) = ip(src.0);
        match cmd {
            Command::UpdateBegin => {
                let Ok((flags, pkg)) = payload::parse_update_begin(payload) else { return (Status::Malformed, 0) };
                let foreign = flags & payload::BEGIN_FOREIGN != 0;
                let downgrade = flags & payload::BEGIN_DOWNGRADE != 0;
                match ctx.update.begin(foreign, downgrade, &pkg, now) {
                    Ok(count) => {
                        self.effect(Effect::UpdateStarted);
                        let v = pkg.version;
                        let staging = slot_letter(ctx.update.verify_note().0);
                        self.log.push(
                            now,
                            format_args!(
                                "update begun by {a}.{b}.{c}.{d}:{}: version {}.{}.{}{}, slot {}",
                                src.1,
                                v.major,
                                v.minor,
                                v.build,
                                if downgrade { " (downgrade)" } else { "" },
                                staging
                            ),
                        );
                        let r = payload::BeginReply { block_size: mgmt::BLOCK_DATA as u16, block_count: count, one_way: false };
                        p[..7].copy_from_slice(&r.encode());
                        (Status::Ok, 7)
                    }
                    Err(s) => (s, 0),
                }
            }
            Command::UpdateBlock => {
                let Ok(blk) = payload::Block::decode(payload) else { return (Status::Malformed, 0) };
                let r = ctx.update.block(blk.number, blk.crc_ok(), blk.data, now);
                self.note_room(now, ctx);
                match r {
                    Ok(received) => {
                        p[..8].copy_from_slice(&payload::block_reply(blk.number, received));
                        (Status::Ok, 8)
                    }
                    Err(Status::VerificationFailed) => {
                        // 0043: a write failure discards the transfer and is logged.
                        self.log.push(now, format_args!("update: write of block {} to slot {} failed; transfer discarded", blk.number, slot_letter(ctx.update.verify_note().0)));
                        (Status::VerificationFailed, 0)
                    }
                    Err(s) => (s, 0),
                }
            }
            Command::UpdateVerify => {
                if !payload.is_empty() {
                    return (Status::Malformed, 0);
                }
                let r = ctx.update.verify(now);
                self.note_room(now, ctx);
                // Every update step is logged (A1.7): a good verify with the slot and version,
                // a failed one with the check that failed.
                let (slot, v, failed) = ctx.update.verify_note();
                let slot = slot_letter(slot);
                match r {
                    Ok(h) => {
                        self.log.push(now, format_args!("update verified: slot {slot} {}.{}.{}", v >> 24, (v >> 16) & 0xFF, v & 0xFFFF));
                        p[..32].copy_from_slice(&h);
                        (Status::Ok, 32)
                    }
                    Err(s) => {
                        // The check that failed; a write failure is logged as such, and a verify
                        // with no transfer changes nothing.
                        if let (Status::VerificationFailed, Some(word)) = (s, failed) {
                            self.log.push(now, format_args!("update verify failed: {word}"));
                        }
                        (s, 0)
                    }
                }
            }
            Command::UpdateActivate => {
                // Flags (one byte, checked as structure, 0056): bit 0 foreign image, not supported in
                // this firmware (A1.8a item 3): 56.
                if payload != [0] {
                    return (Status::NotSupported, 0);
                }
                match ctx.update.activate(now) {
                    Ok(()) => {
                        self.reset_pending = true;
                        let (slot, version, _) = ctx.update.verify_note();
                        self.effect(Effect::Restart(Reason::Activated { slot, version }));
                        self.log.push(now, format_args!("update activated by {a}.{b}.{c}.{d}:{}: trial boot follows", src.1));
                        p[0] = 0; // not permanent: a trial boot (A1.8a item 5)
                        (Status::Ok, 1)
                    }
                    Err(s) => (s, 0),
                }
            }
            Command::UpdateAbort => {
                if !payload.is_empty() {
                    return (Status::Malformed, 0);
                }
                // No update state (no UPDATE_BEGIN accepted since the start, also in a trial
                // image): 0 with restart needed 0; nothing changes, no 10-minute restart; it is
                // logged (A1.8 "No transfer in progress"; 0074 point 1).
                if !ctx.update.begun() {
                    self.log.push(now, format_args!("update abort by {a}.{b}.{c}.{d}:{}: no update state", src.1));
                    p[0] = 0;
                    return (Status::Ok, 1);
                }
                // A second abort: 0, no effect, not logged again (0063 addendum).
                if ctx.update.abort(now) {
                    self.log.push(now, format_args!("update aborted by {a}.{b}.{c}.{d}:{}", src.1));
                }
                p[0] = 1; // a RESTART is needed to leave the update state (A1.8)
                (Status::Ok, 1)
            }
            Command::Rollback => {
                if !payload.is_empty() {
                    return (Status::Malformed, 0);
                }
                match ctx.update.rollback(now) {
                    Ok(r) => {
                        self.reset_pending = true;
                        // Its line of A1.8 is the last entry before the reset (0068 addendum).
                        self.effect(Effect::Restart(Reason::Rollback(r)));
                        self.log.push(now, format_args!("ROLLBACK by {a}.{b}.{c}.{d}:{}", src.1));
                        (Status::Ok, 0)
                    }
                    Err(s) => (s, 0),
                }
            }
            // RETURN_TO_STOCK, ENTER_VENDOR_RECOVERY: always 56 (A1.8a items 2, 4).
            _ => (Status::NotSupported, 0),
        }
    }

    /// `SET_CONFIG` (A1.6; Table M-3): validated as a whole, then stored; the reply carries every
    /// item after the change; a network change is applied after the reply.
    fn set_config(&mut self, src: Addr, payload: &[u8], ctx: &mut Ctx<'_>, p: &mut [u8]) -> (Status, usize) {
        let now = ctx.now_ms;
        let Ok(new) = Config::decode(payload) else { return (Status::Malformed, 0) };
        let cur = Config::decode_or_default(ctx.config);
        // Region change while a P2 session runs: 57, before the command-specific codes (A1.6 C-6).
        if new.region.is_some_and(|r| Some(r) != cur.region) && ctx.p2_session {
            return (Status::P2SessionRuns, 0);
        }
        // Region change while armed or keyed on either level: 50, also before the value checks
        // (A1.6 C-6; T-A1-25). On level 1 an armed radio has a P2 session, so 57 comes first.
        if new.region.is_some_and(|r| Some(r) != cur.region) && ctx.armed {
            return (Status::Armed, 0);
        }
        // Armed or keyed, with no item that drops the arm: 50, nothing written, the TX state
        // unchanged (A1.9; B2.3 "Flash work"; 0126). Decided before every value check, as the
        // region's 50 above (Table A1-3: 50 before the command-specific codes).
        if ctx.armed && !drops_arm(&new, &cur, (ctx.own_ip, ctx.own_mask)) {
            return (Status::Armed, 0);
        }
        // While C-3 is lost, only a write of every C-3 item ends it; one of some gets 48, before
        // the 62 of S2 and T3 (A1.6 "Lost"; 0072 points 5, A, G).
        if ctx.c3_lost && has_c3(&new) && !every_c3(&new) {
            return (Status::InvalidConfig, 0);
        }
        // S2 and T3 need the build's P-PWR-2 (Table M-3 note; A1.12; 0094 (b)): 62 without it;
        // with it, at most the build's values (A3.4 rule 1: tightened only).
        match (new.touches_calibrated_limits(), crate::calset::build_s2_t3()) {
            (false, _) => {}
            (true, None) => return (Status::NeedsCalibration, 0),
            (true, Some((s2, t3))) => {
                // An SWR below 1.0 is no SWR (spec 7e4b018c): 48.
                if new.swr_s2_x100.is_some_and(|v| v < 100) {
                    return (Status::InvalidConfig, 0);
                }
                let above_s2 = new.swr_s2_x100.is_some_and(|v| v as u32 * 10 > s2);
                let above_t3 = new.pa_temp_t3.is_some_and(|v| v as i64 * 100 > t3 as i64);
                if above_s2 || above_t3 {
                    return (Status::NotAllowed, 0);
                }
            }
        }
        let mut m = cur;
        macro_rules! take {
            ($f:ident) => {
                if new.$f.is_some() {
                    m.$f = new.$f;
                }
            };
        }
        take!(address_mode);
        take!(address);
        take!(netmask);
        take!(gateway);
        take!(default_level);
        take!(region);
        take!(max_tx_time_ms);
        for i in 0..payload::MAX_BANDS {
            if new.band_limit[i].is_some() {
                m.band_limit[i] = new.band_limit[i];
            }
        }
        if new.allow_count.is_some() {
            m.allow_count = new.allow_count;
            m.allow = new.allow;
        }
        // Validate the result as a whole (A1.6 C-4): 48 invalid, 49 looser than built-in.
        if let Some(t) = m.max_tx_time_ms {
            if t > BUILTIN_TX_TIME_MS {
                return (Status::NotAllowed, 0);
            }
            if t == 0 {
                return (Status::InvalidConfig, 0);
            }
        }
        for (i, l) in m.band_limit.iter().enumerate() {
            if let Some(l) = l {
                let Some(max) = builtin_band_power(i) else { return (Status::InvalidConfig, 0) };
                if *l > max {
                    return (Status::NotAllowed, 0);
                }
            }
        }
        if !matches!(m.address_mode, None | Some(0) | Some(1)) || !matches!(m.default_level, None | Some(1)) || !matches!(m.region, None | Some(0)) {
            return (Status::InvalidConfig, 0);
        }
        if m.address_mode == Some(1) {
            let (Some(a), Some(k)) = (m.address, m.netmask) else { return (Status::InvalidConfig, 0) };
            if !netcfg::valid_host(a, k) {
                return (Status::InvalidConfig, 0);
            }
            if let Some(g) = m.gateway
                && g != [0; 4] && !netcfg::in_subnet(a, k, g) {
                    return (Status::InvalidConfig, 0);
                }
        }
        if let Some(n) = m.allow_count
            && m.allow[..n as usize].iter().any(|(_, len)| *len > 32) {
                return (Status::InvalidConfig, 0);
            }
        let mut b = [0u8; 256];
        let Some(n) = m.encode(&mut b) else { return (Status::InvalidConfig, 0) };
        let Some(r) = config_reply(&b[..n], p) else { return (Status::TooLarge, 0) };
        let net_changed = (m.address_mode, m.address, m.netmask, m.gateway) != (cur.address_mode, cur.address, cur.netmask, cur.gateway);
        let mut v = heapless::Vec::new();
        let _ = v.extend_from_slice(&b[..n]);
        // While armed (only with an item that drops the arm, 0126): unkey and disarm first, then
        // write the whole request, its other items included (B2.3 "Flash work"; A1.6; A1.9; 0055).
        // The reason: SESSION_CHANGED for a change of the address or netmask in use (A1.6 C-1; it
        // ends the session as well), MAINTENANCE for every other (A1.6 C-3), also with a change
        // into DHCP mode or of the gateway alone, which keep the address in use.
        if ctx.armed {
            self.effect(if address_in_use_changes(&new, &cur, (ctx.own_ip, ctx.own_mask)) { Effect::DisarmForAddressChange } else { Effect::DisarmForMaintenance });
        }
        self.effect(Effect::SetConfig(v, has_c3(&new)));
        if net_changed {
            self.effect(Effect::ApplyNetwork);
        }
        let (a, bb, c, d) = ip(src.0);
        self.log.push(now, format_args!("configuration changed by {a}.{bb}.{c}.{d}:{}{}", src.1, if net_changed { " (network)" } else { "" }));
        // A C-3 loosening toward the built-in value: one entry per item, with the old value, the
        // new value and the source (A1.6 C-3; T-A1-28). Values as in Table M-3; the longest entry
        // ("band_limit[15] 1000 -> 1000" with a 21-character source) fits the 72 bytes of a line.
        let mut loosened = |item: core::fmt::Arguments<'_>, old: u32, new: u32| {
            if new > old {
                self.log.push(now, format_args!("C-3 loosened: {item} {old} -> {new} by {a}.{bb}.{c}.{d}:{}", src.1));
            }
        };
        if let (Some(o), Some(n)) = (cur.max_tx_time_ms, new.max_tx_time_ms) {
            loosened(format_args!("max_tx_time_ms"), o, n);
        }
        for i in 0..payload::MAX_BANDS {
            if let (Some(o), Some(n)) = (cur.band_limit[i], new.band_limit[i]) {
                loosened(format_args!("band_limit[{i}]"), o as u32, n as u32);
            }
        }
        if let (Some(o), Some(n)) = (cur.swr_s2_x100, new.swr_s2_x100) {
            loosened(format_args!("swr_s2_x100"), o as u32, n as u32);
        }
        if let (Some(o), Some(n)) = (cur.pa_temp_t3, new.pa_temp_t3) {
            loosened(format_args!("pa_temp_t3"), o as u32, n as u32);
        }
        (Status::Ok, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(c: &Config) -> std::vec::Vec<u8> {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    }

    #[test]
    fn the_key_path_s_limits_hold_the_measurement_cap_over_the_persistent_ones_0105() {
        let mut c = Config::factory();
        c.band_limit[4] = Some(30);
        let cfg = enc(&c);
        let persistent = crate::record::band_limits_mw(&cfg);
        assert_eq!(key_band_limits(&cfg, None), persistent, "no flag: the persistent limits");
        assert_eq!(key_band_limits(&[0xFF; 3], None), [0; crate::record::TX_BANDS.len()], "fail closed");
        #[cfg(feature = "measurement")]
        {
            let l = key_band_limits(&cfg, Some((5_000, 25)));
            assert_eq!(l[0], 5_000, "1.8 MHz: the cap under its 100 W");
            assert_eq!(l[4], 3_000, "14 MHz: its 3 W C-3 limit under the cap");
            assert_eq!(l[9], 5_000, "50 MHz: the flag's cap, not 0 W (0128)");
            assert_eq!(key_band_limits(&[0xFF; 3], Some((5_000, 25))), [0; crate::record::TX_BANDS.len()]);
        }
        #[cfg(not(feature = "measurement"))]
        assert_eq!(key_band_limits(&cfg, Some((5_000, 25))), persistent, "a release build has no flag");
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_session_end_clears_the_measurement_flag_everywhere_and_closes_50_mhz_again() {
        // fw-m2's review of 648b2a1 (blocker; Annex P: the flag is cleared at every session end).
        // The flag set between sessions: server, TX core and key path agree.
        let f = Some((5_000, 25));
        let mut k = g7250_safety::keypath::KeyPath::new();
        assert_eq!(flag_sync(None, false, f, true), FlagSync::Set(f), "set by command");
        k.set_measurement(f);
        let mut tx_active = true;
        let mut server = f;
        assert_eq!(flag_sync(k.measurement(), tx_active, server, false), FlagSync::Keep);
        let factory = enc(&Config::factory());
        assert_eq!(closed_by_limits(&factory, k.measurement()) & 1 << BAND_50_MHZ, 0, "50 MHz open for its limits");
        // The session ends: the TX core drops its flag (TxCore::drop), the key path ends its
        // session (p2 Event::Ended, address_changed).
        tx_active = false;
        k.session_end();
        let sync = flag_sync(k.measurement(), tx_active, server, false);
        assert_eq!(sync, FlagSync::Clear, "cleared everywhere, not set again from the server's cap");
        // What the board does for Clear (measurement::sync): the server and the key path.
        server = None;
        k.set_measurement(None);
        assert_ne!(closed_by_limits(&factory, k.measurement()) & 1 << BAND_50_MHZ, 0, "50 MHz closed again (0084)");
        assert_eq!(key_band_limits(&factory, k.measurement())[BAND_50_MHZ], 0);
        // And it stays cleared at every later pass.
        assert_eq!(flag_sync(k.measurement(), tx_active, server, false), FlagSync::Keep);
        // A fault entry with the session still running: the same Clear.
        k.set_measurement(f);
        assert_eq!(flag_sync(k.measurement(), false, f, false), FlagSync::Clear);
    }

    #[cfg(feature = "measurement")]
    #[test]
    fn a_flag_set_by_command_after_a_session_end_in_the_same_pass_is_set_not_cleared() {
        // fw-m2's review of f906676: a session end late in a net pass (p2.tick, a CNC stop or
        // takeover, address_changed) and a SET_MEASUREMENT_FLAG handled in the same pass, before
        // the next sync: the reply said set, so the flag is set, not cleared with the old one.
        let old = Some((5_000, 25));
        for new in [Some((3_000, 25)), old, None] {
            let mut k = g7250_safety::keypath::KeyPath::new();
            k.set_measurement(old);
            k.session_end();
            // The TX core dropped the old flag; the server holds the command's.
            assert_eq!(flag_sync(k.measurement(), false, new, true), FlagSync::Set(new), "{new:?}");
            // No command since: the drop clears it, as before.
            assert_eq!(flag_sync(k.measurement(), false, old, false), FlagSync::Clear);
        }
        // fw-m2's review of caa25f5: the command is synced directly after server.handle, so a
        // fault entered later in the request block finds it applied, and its drop clears it
        // (Annex P: cleared at every fault entry), the mark already taken.
        let mut k = g7250_safety::keypath::KeyPath::new();
        assert_eq!(flag_sync(None, false, old, true), FlagSync::Set(old));
        k.set_measurement(old);
        assert_eq!(flag_sync(k.measurement(), false, old, false), FlagSync::Clear, "TxCore::drop(Fault) after the command");
    }

    #[test]
    fn under_the_measurement_flag_50_mhz_has_the_flag_s_cap_and_is_closed_only_by_c3_or_its_chain_a_bit_0128() {
        let fifty = 1 << 9;
        let all = (1u16 << crate::record::TX_BANDS.len()) - 1;
        let f = Some((5_000, 25));
        let factory = enc(&Config::factory());
        assert_eq!(crate::record::TX_BANDS[BAND_50_MHZ].0, 50_000_000, "the 50 MHz entry");
        // The emulator keying build holds P-PWR-2 (50 MHz 90 W): open there, as any band; the rest
        // of this test is about the builds without it.
        if cfg!(feature = "emu-keys") {
            assert_eq!(crate::record::TX_BANDS[BAND_50_MHZ].2, 900);
            assert_eq!(closed_by_limits(&factory, None) & fifty, 0, "50 MHz open with P50 set");
            assert_eq!(key_band_limits(&factory, None)[9], 90_000);
            return;
        }
        assert_eq!(crate::record::TX_BANDS[BAND_50_MHZ].2, 0, "built in at 0 W until P-PWR-2");
        // Without the flag: 50 MHz closed, 0 W (0084), in every build without P-PWR-2.
        assert_eq!(closed_by_limits(&factory, None), fifty);
        assert_eq!(key_band_limits(&factory, None)[9], 0);
        #[cfg(feature = "measurement")]
        {
            // The flag's cap at 50 MHz, not min(cap, its tx_band maximum of 0 W).
            assert_eq!(measurement_band_cap(5_000, 9), 5_000);
            assert_eq!(key_band_limits(&factory, f)[9], 5_000);
            assert_eq!(closed_by_limits(&factory, f), 0, "50 MHz not closed by its built-in 0 W under the flag");
            // A stored C-3 limit at 50 MHz still holds (the C-3 check is unchanged): 0 closes it.
            let mut c = Config::factory();
            c.band_limit[9] = Some(0);
            assert_eq!(key_band_limits(&enc(&c), f)[9], 0);
            assert_eq!(closed_by_limits(&enc(&c), f), fifty);
            // A configuration that does not decode: every band closed, 0 W, flag or not.
            assert_eq!(closed_by_limits(&[0xFF; 3], f), u16::MAX);
            // 50 MHz keys only with its TX filter bit confirmed (0123): none is, so it stays closed.
            assert_eq!(closed_bands(&factory, f), all);
            assert_eq!(closed_by_limits(&factory, f) | crate::provisional_rf::closed_mask(&crate::provisional_rf::CHAIN_A_BIT), closed_bands(&factory, f));
        }
        // A release build has no flag: 50 MHz closed and 0 W whatever is passed.
        #[cfg(not(feature = "measurement"))]
        {
            assert_eq!(closed_by_limits(&factory, f), fifty);
            assert_eq!(closed_bands(&factory, f), fifty);
            assert_eq!(key_band_limits(&factory, f)[9], 0);
        }
        let _ = all;
    }

    #[test]
    fn closed_bands_from_the_built_in_and_the_c3_limits_0084() {
        // A release build closes for the limits alone; a measurement build adds its own (0123).
        #[cfg(not(feature = "measurement"))]
        assert_eq!(closed_bands(&[0u8; 0], None), closed_by_limits(&[0u8; 0], None));
        // 50 MHz: 0 W built in until P-PWR-2 (0079), so closed; the emulator keying build holds
        // P-PWR-2 (90 W), so open there.
        let fifty = if crate::record::TX_BANDS[9].2 == 0 { 1 << 9 } else { 0 };
        assert_eq!(fifty == 0, cfg!(feature = "emu-keys"));
        assert_eq!(closed_by_limits(&enc(&Config::factory()), None), fifty, "50 MHz: closed only at 0 W (0079)");
        let mut c = Config::factory();
        c.band_limit[4] = Some(0);
        c.band_limit[5] = Some(50);
        assert_eq!(closed_by_limits(&enc(&c), None), fifty | 1 << 4, "a C-3 limit of 0 closes its band; 5 W does not");
        // C-3 lost: the radio sees 0 W on every band (mgmt_init::merged_config).
        let mut lost = Config::factory();
        for l in lost.band_limit.iter_mut().take(crate::record::TX_BANDS.len()) {
            *l = Some(0);
        }
        assert_eq!(closed_bands(&enc(&lost), None), (1 << crate::record::TX_BANDS.len()) - 1);
        // A configuration that does not decode: every band closed, as band_limits_mw gives 0 W
        // on every band for it (fw review F4).
        assert_eq!(closed_bands(&[0xFF; 3], None), u16::MAX, "fail closed");
        assert_ne!(closed_bands(&enc(&Config::factory()), None), u16::MAX, "a good configuration is not read as one that fails");
    }
}
