// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Board side of the firmware update (A1.8): the stager of `g7250-update` on the raw flash, the
//! boot record in the store, the trial boot's self-confirmation (U-6).
//!
//! Self-confirmation (A1.8; 0044): a trial image confirms itself once it has run at least
//! [`trial::CONFIRM_AFTER_MS`] with the network up (CH394 initialised, management socket open: the main
//! loop only runs then), the main loop running (the check is in it), the watchdog serviced (the
//! watchdog task refreshed it within the last second) and no class 2 fault ([`class2_fault`]). No
//! host is needed. If it has not begun to confirm itself [`trial::LIMIT_MS`] (60 s) after its start, the main
//! task (not the network loop, so that a network that never comes up cannot stop it) makes a
//! commanded reset; the boot stage finds the attempt used and starts the previous image. A reset
//! for any other reason before the confirmation (crash, watchdog, power loss) does the same: the
//! attempt was recorded before the jump. Until confirmed, arms are refused with `MAINTENANCE`.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static CLASS2: AtomicBool = AtomicBool::new(false);
static TRIAL_PENDING: AtomicBool = AtomicBool::new(false);
static WDG_PET_MS: AtomicU32 = AtomicU32::new(0);
/// The longest time between two refreshes of the IWDG since start, ms (GET_STATS
/// wdg_gap_max_ms): the bench sees a starved watchdog task before it resets the MCU.
static WDG_GAP_MAX_MS: AtomicU32 = AtomicU32::new(0);
static WDG_PETTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A class 2 fault was seen in this run (0007 sub-decision 5): the safe state found not held, a
/// watchdog reset seen at start-up. A trial image with one never confirms itself.
pub fn set_class2_fault() {
    CLASS2.store(true, Ordering::Relaxed);
}
pub fn class2_fault() -> bool {
    CLASS2.load(Ordering::Relaxed)
}
/// The watchdog task refreshed the IWDG at `now_ms`.
pub fn watchdog_petted(now_ms: u64) {
    let now = now_ms as u32;
    // Only the watchdog task writes these, so a load and a store do not race.
    if WDG_PETTED.swap(true, Ordering::Relaxed) {
        let gap = now.wrapping_sub(WDG_PET_MS.load(Ordering::Relaxed));
        WDG_GAP_MAX_MS.fetch_max(gap, Ordering::Relaxed);
    }
    WDG_PET_MS.store(now, Ordering::Relaxed);
}
/// The longest time between two refreshes of the IWDG since start, ms (GET_STATS wdg_gap_max_ms).
pub fn watchdog_gap_max_ms() -> u32 {
    WDG_GAP_MAX_MS.load(Ordering::Relaxed)
}
fn watchdog_serviced(now_ms: u64) -> bool {
    (now_ms as u32).wrapping_sub(WDG_PET_MS.load(Ordering::Relaxed)) < 1000
}
/// The running image is a trial that has not confirmed itself.
pub fn trial_pending() -> bool {
    TRIAL_PENDING.load(Ordering::Relaxed)
}
/// The trial's state as g7250_update::trial judges it (B2.3-ae: its confirmation and its limit).
pub fn trial_state() -> trial::TrialState {
    trial::TrialState::new(trial_pending())
}
/// The criterion of 0044 at `now_ms`, checked from the main loop, which runs from
/// `network_up_ms` on (CH394 initialised, management socket open).
pub fn may_confirm(now_ms: u64, network_up_ms: u64) -> bool {
    trial::may_start(now_ms, network_up_ms)
        && watchdog_serviced(now_ms)
        && !class2_fault()
        && g7250_board::safe::holds()
}

use crate::mgmt_init::NvStore;
use g7250_board::flash::RawFlash;
use g7250_layout::header::Kind as ImageKind;
use g7250_layout::{Range, Slot, Writer};
use g7250_proto::mgmt::Status;
use g7250_proto::mgmt::payload::Package;
use g7250_radio::mgmt::Updater;
use g7250_update::boot::{self, UpdateState};
use g7250_update::image;
use g7250_update::stage::{Offer, Refusal, Running, Stager};
use g7250_update::trial;

/// Room the store keeps free at UPDATE_BEGIN for staging marks (one flash word each).
const MARK_ROOM: u32 = 4096;

const APP_RAM: Range = Range::new(0x2400_0000, 0x2402_0000);

// UPDATE_VERIFY's bound (g7250_update::stage::VERIFY_BOUND_MS, a whole slot) and the watchdog
// task's period inside the IWDG's timeout: nothing feeds the IWDG during the verify's hash and
// image check. The bound was worked out at this core clock.
const _: () = assert!(g7250_update::stage::VERIFY_CORE_HZ == g7250_board::console::CORE_HZ as u64);
const _: () = assert!(g7250_update::stage::VERIFY_BOUND_MS + crate::WDG_PET_MS <= g7250_board::wdg::TIMEOUT_MS as u64);

pub struct BoardUpdate {
    pub stager: Stager,
    pub run: Running,
    /// Update state at start (IDENTIFY tag 10).
    pub state: UpdateState,
    /// The other slot as last judged (IDENTIFY tag 9; A1.8 "Integrity in `IDENTIFY`"): 0 none,
    /// 1 good, 2 bad; its version if good; the failed check for the log.
    pub other: u8,
    pub other_version: u32,
    pub other_failed: Option<&'static str>,
}

impl BoardUpdate {
    /// From the boot record at start.
    pub fn new(mut store: Option<&mut NvStore>, slot: Slot) -> Self {
        let rec = store.as_deref_mut().and_then(|s| boot::load(s).ok().flatten());
        let state = boot::state(rec, slot);
        let run = Running { slot, version: g7250_board::FW_VERSION, hw_revision: 0, trial: state == UpdateState::Trial, app_ram: APP_RAM, on_emulator: g7250_board::emulator::present };
        TRIAL_PENDING.store(run.trial, Ordering::Relaxed);
        let mut u = BoardUpdate { stager: Stager::new(), run, state, other: 0, other_version: 0, other_failed: None };
        u.judge(store);
        u
    }

    /// Judge the other slot: at start, at a good verify, at each `ROLLBACK` (0067 point 4).
    pub fn judge(&mut self, store: Option<&mut NvStore>) {
        self.judge_with(store, None);
    }

    /// [`Self::judge`], with the other slot's image check already made when `checked` is given:
    /// a good verify's, of the same slot with the same RAM range and emulator test
    /// (Stager::take_checked), and nothing has written the slot since.
    fn judge_with(&mut self, store: Option<&mut NvStore>, checked: Option<g7250_layout::header::Header>) {
        let other = self.run.slot.other();
        let open = store.and_then(|s| boot::staging_open(s).ok().flatten()) == Some(other);
        let c = match checked {
            Some(h) => Ok(h),
            None => {
                let mut io = RawFlash::new(Writer::Application { running: self.run.slot });
                image::check_for(&mut io, ImageKind::Application, other.range(), APP_RAM, &mut || {}, g7250_board::emulator::present)
            }
        };
        self.other = boot::integrity(open, &c);
        self.other_version = if self.other == 1 { c.map_or(0, |h| h.fw_version) } else { 0 };
        self.other_failed = c.err().map(|e| e.word());
    }

    /// The trial's self-confirmation (U-6) at `now_ms`, the network up since `network_up_ms`:
    /// the boot record written through trial::TrialState::try_confirm, so a write that started
    /// before the 60 s counts however long it takes, and none starts at or after them (B2.3
    /// "time over flash work"; B2.3-ae). Returns true when the record was written.
    ///
    /// That rests on this write and main.rs trial_limit running on the same thread-mode executor
    /// (the net task and the main task, spawned on main's executor): trial_limit cannot run while
    /// the write is under way. Moving either to SAFETY_EXECUTOR, or an await inside the write,
    /// would break it (fw-m2's N1).
    pub fn confirm(&mut self, store: Option<&mut NvStore>, now_ms: u64, network_up_ms: u64) -> bool {
        let Some(s) = store else { return false };
        let slot = self.run.slot;
        let mut t = trial_state();
        if !t.try_confirm(now_ms, network_up_ms, || boot::confirm(s, slot).is_ok()) {
            return false;
        }
        TRIAL_PENDING.store(t.pending(), Ordering::Relaxed);
        self.run.trial = false;
        self.state = UpdateState::Normal;
        true
    }
}

fn status(r: Refusal) -> Status {
    Status::from_u16(r as u16).unwrap_or(Status::VerificationFailed)
}

/// The [`Updater`] of one management request: the stager and the store.
pub struct Port<'a> {
    pub u: &'a mut BoardUpdate,
    pub store: Option<&'a mut NvStore>,
}

impl Updater for Port<'_> {
    fn begin(&mut self, foreign: bool, downgrade: bool, p: &Package, now: u64) -> Result<u32, Status> {
        let o = Offer {
            foreign,
            downgrade,
            header_version: p.header_version,
            component: p.component,
            hardware_id: p.hardware_id,
            min_hw_revision: p.min_hw_revision,
            version: g7250_layout::header::version(p.version.major, p.version.minor, p.version.build),
            length: p.length,
            sha256: p.sha256,
            signature_len: p.signature_len,
            target_slot: p.target_slot,
        };
        let n = self.u.stager.begin(&o, &self.u.run, now).map_err(status)?;
        // Room in the store for the staging marks of this transfer, so that no block and no
        // verify needs a second erase (0069: one erase per request; here it is BEGIN's own).
        // Without a store, or when even a compaction cannot free the room (Store::reserve
        // refuses then), the transfer cannot record its marks: BEGIN is refused as a write
        // failure (55, B2.3) and nothing is staged.
        let why = match self.store.as_deref_mut().map(|s| s.reserve(MARK_ROOM)) {
            Some(Ok(())) => None,
            Some(Err(g7250_store::Error::TooLarge)) => Some("no room in the store for the staging marks"),
            Some(Err(_)) => Some("the store could not make room"),
            None => Some("no store"),
        };
        if let Some(why) = why {
            g7250_board::println!("update: BEGIN refused: {}", why);
            self.u.stager.abort(now);
            return Err(Status::VerificationFailed);
        }
        Ok(n)
    }

    fn block(&mut self, n: u32, crc_ok: bool, data: &[u8], now: u64) -> Result<u32, Status> {
        let mut io = RawFlash::new(Writer::Application { running: self.u.run.slot });
        let r = self.u.stager.block_marked(self.store.as_deref_mut(), &mut io, &self.u.run, n, crc_ok, data, now);
        if self.u.stager.staging_marked() {
            // From the first erase until a good verify: tag 9 = 0.
            (self.u.other, self.u.other_version) = (0, 0);
        }
        r.map_err(status)
    }

    fn verify(&mut self, now: u64) -> Result<[u8; 32], Status> {
        let mut io = RawFlash::new(Writer::Application { running: self.u.run.slot });
        let h = self.u.stager.verify_marked(self.store.as_deref_mut(), &mut io, &self.u.run, now).map_err(status)?;
        // The judgement of the other slot reuses the verify's image check of that slot: one pass
        // over it, not two, while nothing feeds the IWDG (stage::VERIFY_BOUND_MS).
        let checked = self.u.stager.take_checked();
        self.u.judge_with(self.store.as_deref_mut(), checked);
        Ok(h)
    }

    fn room_made(&mut self) -> bool {
        self.u.stager.take_room_made()
    }

    fn verify_note(&self) -> (u8, u32, Option<&'static str>) {
        let slot = g7250_update::stage::slot_code(self.u.run.slot.other());
        (slot, self.u.stager.staged_version().unwrap_or(0), self.u.stager.verify_failure())
    }

    fn activate(&mut self, now: u64) -> Result<(), Status> {
        let Some(s) = self.store.as_deref_mut() else { return Err(Status::VerificationFailed) };
        self.u.stager.activate(s, &self.u.run, now).map_err(status)
    }

    fn abort(&mut self, now: u64) -> bool {
        self.u.stager.abort(now)
    }

    fn status(&self) -> (u8, u32, u32) {
        self.u.stager.status()
    }

    fn rollback(&mut self, _now: u64) -> Result<g7250_radio::mgmt::Rollback, Status> {
        // During a trial boot or in the update state: 58. Without a good image of this firmware
        // in the other slot (IDENTIFY tag 9): 55, nothing changes (A1.8 "ROLLBACK"; 0064).
        self.u.stager.rollback_allowed(&self.u.run).map_err(status)?;
        self.u.judge(self.store.as_deref_mut());
        if self.u.other != 1 {
            return Err(Status::VerificationFailed);
        }
        let to_ver = self.u.other_version;
        let Some(s) = self.store.as_deref_mut() else { return Err(Status::VerificationFailed) };
        boot::rollback(s, self.u.run.slot).map_err(|_| Status::VerificationFailed)?;
        let code = g7250_update::stage::slot_code;
        Ok(g7250_radio::mgmt::Rollback { from: (code(self.u.run.slot), self.u.run.version), to: (code(self.u.run.slot.other()), to_ver) })
    }

    fn in_progress(&self) -> bool {
        self.u.stager.in_progress() || self.u.run.trial
    }

    fn begun(&self) -> bool {
        self.u.stager.in_progress()
    }
}
