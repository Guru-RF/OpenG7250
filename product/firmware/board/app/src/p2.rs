// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! G7250-P2 on the board, step 3: sockets of Table B2-1, session (B5), register map (B8),
//! capability record (B4) and the High Priority status packet (B9.2). DDC0 I&Q (B6) comes in the
//! next step: `STREAM_STATUS` reports DDC0 as not running.

use g7250_board::println;
use g7250_ch394::{Ch394, Error as ChError};
use g7250_proto::ratelimit::apart;
use g7250_radio::regmap::{self, EndDrop, Pair, RegMap};
use g7250_radio::session::{Addr, CnC, EndReason, Event, Session};
use core::cell::RefCell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::ThreadModeRawMutex;
use g7250_radio::duc_fifo::DucFifo;
use g7250_safety::keypath::{KeyPath, Requests};
use g7250_safety::tx::{ArmContext, DropReason, KeyContext, TxCore};

/// The DUC FIFO (B10.7), 20 packets; static, so its 29 KB stay out of the task's stack. In DTCM,
/// out of the AXI RAM of the stack (openg7250 on the AXI RAM at 94 %, 1594966a): only the CPU
/// touches it (filled by copy from the CH394 read, whose BDMA reaches only SRAM4; drained to the
/// FPGA bus on GPIOE, no DMA). The section is NOLOAD and main zeroes it at start
/// (rx::clear_dtcm), and all-zero bytes are DucFifo::new() (duc_fifo tests).
///
/// A thread-mode lock, not a critical section (keyed 48's M2', openg7250's go): its only users
/// are [`duc`]'s callers, P2's methods, which run in the net task in thread mode; no interrupt
/// handler (the DRDY service in rx.rs among them) and no other executor (the safety executor's
/// tx_path) reaches DUC. So interrupts stay on for every access, the 1440-byte copy of a push
/// included (it held DRDY off up to 46 us, duc_lock_max_us on emu's 4a77bf73 run), and a use
/// from an interrupt would panic, not race.
#[unsafe(link_section = ".dtcm")]
static DUC: Mutex<ThreadModeRawMutex, RefCell<DucFifo<20>>> = Mutex::new(RefCell::new(DucFifo::new()));

fn duc<R>(f: impl FnOnce(&mut DucFifo<20>) -> R) -> R {
    DUC.lock(|d| f(&mut d.borrow_mut()))
}

/// Values of a DUC-specific packet used clamped are logged (A1.7) and counted in the key path.
fn log_clamped(c: g7250_safety::cw::Clamped) {
    // The texts of Table B10-1 and B10.5a item 1 (0046, SF-23), after the module prefix.
    if let Some(ms) = c.hang {
        println!("p2: CW hang delay {} clamped to 2000", ms);
    }
    if let Some(s) = c.speed {
        println!("p2: CW speed {} used as 60", s);
    }
}

/// Socket numbers (Table B2-1 rows 1-8).
pub const S1024: u8 = 0;
pub const S1025: u8 = 1;
pub const S1026: u8 = 2;
pub const S1027: u8 = 3;
pub const S1029: u8 = 4;
pub const S1035: u8 = 5;
pub const S7250: u8 = 6;
pub const S7251: u8 = 7;
pub const PORTS: [(u8, u16); 7] = [(S1024, 1024), (S1025, 1025), (S1026, 1026), (S1027, 1027), (S1029, 1029), (S1035, 1035), (S7250, 7250)];
// Table B2-1 (B2.3): exactly these P2 ports, each on its own socket, 7250 one socket for both
// directions; never 1028 (0017) nor 1036 and up (one DDC); socket 7 is management's (7251), so
// 7 for P2 and one for management (gap list B2.3-a, -b, -c, -d, -l).
const _: () = {
    let want: [u16; 7] = [1024, 1025, 1026, 1027, 1029, 1035, 7250];
    let mut i = 0;
    while i < PORTS.len() {
        assert!(PORTS[i].1 == want[i], "Table B2-1 ports");
        assert!(PORTS[i].0 as usize == i && PORTS[i].0 != S7251, "one socket each, not management's");
        assert!(PORTS[i].1 != 1028 && !(PORTS[i].1 >= 1036 && PORTS[i].1 < 7250), "no 1028, no 1036 and up");
        // The socket's buffers (Table B2-2, g7250_proto::sockets) are those of this port.
        assert!(g7250_proto::sockets::TABLE[i].port == PORTS[i].1, "Table B2-2 in socket order");
        i += 1;
    }
    assert!(g7250_proto::sockets::TABLE[S7251 as usize].port == 7251, "socket 7: management");
};

/// Wideband ADC0 data (B6.10) is offered: false until a source of raw ADC0 blocks is cleared
/// through the HIS (HIS 80 names no FPGA command for them; HIS-01, HIS-18). Until then record
/// `streams` bit 4, `wb_format` and `wb_frame` are 0, and an enable gets reason 2
/// (g7250_radio::wideband frames the packets once there is one).
const WB_OFFERED: bool = false;


pub struct P2 {
    pub session: Session,
    /// While no session runs, the set-up sockets are read before the High Priority socket
    /// (B5.1a; session::SetupFirst; net.rs hp_may_read).
    pub setup_first: g7250_radio::session::SetupFirst,
    /// The longest stretch between two checks of port 1027 in a session (0054; net.rs).
    pub hp_gap: g7250_radio::session::GapMeter,
    pub regs: RegMap,
    /// P-RX-2 from the calibration set (0060), if it holds a valid one. DDC0 is offered only
    /// with it and the FPGA bus permit.
    pub rx_cal: Option<g7250_safety::rx_frame::RxCal>,
    pub tx: TxCore,
    /// The network key path (B10.1, B10.5, B10.10; behind the calibration gate).
    pub key: KeyPath,
    /// The DDC0 stream (B6): frame state, port 1035 counter, the packet being filled.
    /// The DDC0 stream engine; it also keeps byte 30 bit 0 (Ddc0::take_overrun), cleared at a
    /// session end (fw-m4's F1).
    ddc0: g7250_radio::ddc::Ddc0,
    seq_status: u32,
    /// Port 7250 sequence numbers per destination (B2.7; 0051): the session's counter for the
    /// owner's register destination, and one for every answer to a non-owner (NOT_OWNER and
    /// CAP_REQUEST answers, the refused-session and update answers), reset only by a reset of
    /// the radio.
    seq7250: regmap::Port7250Seq,
    /// The unasked capability record (B4.4 item 2): once per session, at most once per 1 s per
    /// destination, in parts, one per tick (0054), all within 50 ms (0059); host-tested in
    /// g7250_radio::unasked.
    unasked: g7250_radio::unasked::Unasked,
    /// The limits on answers to non-owners: `CAP_REQUEST` (B4.4 item 3) and `NOT_OWNER` (B8.5)
    /// (g7250_radio::reggate).
    answer_limits: g7250_radio::reggate::AnswerLimits,
    /// Link refusals (B5.8): once per 100 ms per source, 10 per second in total.
    /// B5.8: the LINK_STATUS and STREAM_STATUS answer on a slow link, to run requests and to
    /// CAP_REQUEST alike, under one limit.
    refused: g7250_radio::session::SlowLinkAnswer,
    /// When the High Priority status packet goes (B9.4; g7250_radio::telemetry::StatusClock).
    status_clock: g7250_radio::telemetry::StatusClock,
    /// `SENSOR_VALID` of the latest sensor step, for the push in sync_tx_state.
    tlm_valid_next: u32,
    pub link_ok: bool,
    pub dropped_reg_from_7250: u64,
    pub dropped_not_owner: u64,
    /// DUC I&Q discarded whole before the FIFO (B10.7: not the owner's, no session, record
    /// `tx` bit 1 or 4 = 0, a DUC-specific refusal standing, an update; `GET_STATS` drop_1029),
    /// and of these those from another source or with no session (duc_foreign), and those from
    /// the owner while record `tx` bit 1 or 4 is 0 (duc_not_tx; Table M-6).
    pub duc_iq_ignored: u64,
    pub duc_foreign: u64,
    /// B11.15: the subnet in force (set by the net loop every pass) and the packets discarded
    /// from outside it, per port.
    pub subnet: g7250_radio::session::OwnSubnet,
    pub duc_not_tx: u64,
    /// Sequence-number gaps of the owner's packets on 1027 and 1029 in this or the last session
    /// (B11.6; gap_1027, gap_1029).
    pub gaps_1027: g7250_radio::gaps::Gaps,
    pub gaps_1029: g7250_radio::gaps::Gaps,
    /// Whether a DUC stream runs (B2.3 "Beside a DUC stream" items 1 and 2; 0143).
    duc_stream: g7250_radio::ddc::DucStream,
    /// DDC0 reason 17's entry and exit (0148 (c); ddc::MarginWait), judged at each tick.
    margin_wait: g7250_radio::ddc::MarginWait,
    /// Register packets shorter than a register packet (Table B11-1), dropped (drop_7250).
    pub dropped_reg_short: u64,
    /// The key path was keyed after the last call (to empty and arm the FIFO on a change).
    was_keyed: bool,
    /// Armed or keyed at the last P2::note_live (the limits gap's live edge).
    was_live: bool,
    /// The notices to every old owner within 5 s of its takeover (A2.4; g7250_radio::notice).
    notices: g7250_radio::notice::Notices,
    /// The status registers pushed on change with no event of their own (B8.2; radio::pushed).
    pushed: g7250_radio::pushed::Pushed,
    /// The periodic telemetry pushes of B9.4: the 1 s snapshot and the fast registers while
    /// transmitting (g7250_radio::telemetry::TlmClock).
    tlm_clock: g7250_radio::telemetry::TlmClock,
    /// Event pushes waiting for their packet: one per step, at most one per 1 ms (B9.4).
    event_batch: g7250_radio::pushed::Events,
    /// The longest session-event handling and the longest single register-packet send, us
    /// (step_events_us, step_send_us on the console's load line, mgmt::LoadReport; no longer in
    /// GET_STATS since 9fa8e8de).
    pub max_events_us: u64,
    pub max_send_us: u64,
    /// The longest DDC0 slot (P2::ddc0_slot, a frame write included), µs (load line step_slot_us).
    pub max_slot_us: u64,
    /// The longest part of the record's catch-up (P2::record_catch_up), µs (step_catchup_us).
    pub max_catchup_us: u64,
    /// The longest keyed status packet between a pass's entries (P2::status_keyed), µs
    /// (step_stkeyed_us).
    pub max_status_keyed_us: u64,
    /// When the safety tick (tick_key, then tick_limits) last ended, µs (P2::safety_tick_due).
    safety_tick_us: u64,
    /// Takeovers since start (`GET_STATS`; A2.4), and the log limit: one entry per second per
    /// pair of hosts, with the count of the takeovers not logged (A2.4).
    pub takeovers: u64,
    takeover_log: g7250_radio::notice::TakeoverLog,
    pub dropped_record: u64,
    /// A firmware update is in progress (A1.8: STREAM_STATUS reason 10, register writes BUSY).
    pub update_in_progress: bool,
    /// The running image is an unconfirmed trial: arms get `MAINTENANCE` (A1.8; T-A1-24).
    pub trial: bool,
    /// A commanded reset is under way, from its acceptance until the reset or its 59: arms get
    /// `MAINTENANCE` (A1.9, spec 976e69e1; fw-m2's B1). Set by the net task from the server.
    pub reset_under_way: bool,
    /// Last reason-10 answer to a run request during an update (at most one per 100 ms).
    last_update_answer: Option<u64>,
    /// The owner's General packet asks for another frequency encoding than discovery byte 21
    /// (B3.8), as last logged.
    phase_mismatch: bool,
    /// Log entries for net.rs to write ([`Self::take_notes`]; A1.7).
    notes: u8,
    /// A1.3's conflict in this session: the first General byte of the port field that asked for
    /// the management port, logged once per session ([`note::PORT_CONFLICT`]).
    port_conflict: Option<u8>,
    /// The takeover entries of A2.4 for net.rs to write to the log READ_LOG reads (A1.7; at most
    /// one per second per pair: (old owner, new owner, takeovers of this pair not logged since its
    /// last entry); ek35 on 7b918c61, T-A2-09: they went to the console only).
    takeover_entries: heapless::Vec<(Addr, Addr, u32), 4>,
}

/// The log entries P2 hands to net.rs (A1.7): a non-default port not honoured (B2.3), a
/// frequency-encoding mismatch begun or ended (B3.8).
pub mod note {
    pub const PORT_NOT_HONOURED: u8 = 1;
    pub const ENCODING_MISMATCH: u8 = 2;
    pub const ENCODING_MATCH: u8 = 4;
    /// A General packet asked to move a P2 port onto the management port (A1.3; once per session).
    pub const PORT_CONFLICT: u8 = 8;
}

pub type Chip = Ch394<crate::net::CsDevice<'static>>;



impl P2 {
    /// A new P2 at `p`, field by field: the net task's static is made in place, with no 5.5 KB
    /// temporary on the stack that is then moved (board/check-stack.py). Every field is written
    /// (`_every_field_is_written`).
    ///
    /// # Safety
    /// `p` is valid for writes and aligned. What it held is overwritten without a drop.
    pub unsafe fn init_at(p: *mut Self, tx: TxCore, regs: RegMap) {
        use core::ptr::addr_of_mut;
        // STREAM_STATUS before any session (9 in every byte, Table B8-3) is RegMap::new's
        // (B8-SS-d, host-tested in regmap).
        // SAFETY: the caller's.
        unsafe {
            addr_of_mut!((*p).session).write(Session::new());
            addr_of_mut!((*p).setup_first).write(g7250_radio::session::SetupFirst::new());
            addr_of_mut!((*p).regs).write(regs);
            addr_of_mut!((*p).rx_cal).write(None);
            addr_of_mut!((*p).tx).write(tx);
            addr_of_mut!((*p).key).write(KeyPath::new());
            addr_of_mut!((*p).ddc0).write(g7250_radio::ddc::Ddc0::new());
            addr_of_mut!((*p).seq_status).write(0);
            addr_of_mut!((*p).seq7250).write(regmap::Port7250Seq::default());
            addr_of_mut!((*p).unasked).write(g7250_radio::unasked::Unasked::new());
            addr_of_mut!((*p).answer_limits).write(g7250_radio::reggate::AnswerLimits::new());
            addr_of_mut!((*p).refused).write(g7250_radio::session::SlowLinkAnswer::new());
            addr_of_mut!((*p).status_clock).write(g7250_radio::telemetry::StatusClock::default());
            addr_of_mut!((*p).tlm_valid_next).write(0);
            addr_of_mut!((*p).link_ok).write(true);
            addr_of_mut!((*p).dropped_reg_from_7250).write(0);
            addr_of_mut!((*p).dropped_not_owner).write(0);
            addr_of_mut!((*p).duc_iq_ignored).write(0);
            addr_of_mut!((*p).duc_foreign).write(0);
            addr_of_mut!((*p).subnet).write(g7250_radio::session::OwnSubnet::new());
            addr_of_mut!((*p).duc_not_tx).write(0);
            addr_of_mut!((*p).gaps_1027).write(g7250_radio::gaps::Gaps::new(true));
            addr_of_mut!((*p).gaps_1029).write(g7250_radio::gaps::Gaps::new(false));
            addr_of_mut!((*p).duc_stream).write(g7250_radio::ddc::DucStream::default());
            addr_of_mut!((*p).margin_wait).write(g7250_radio::ddc::MarginWait::new());
            addr_of_mut!((*p).dropped_reg_short).write(0);
            addr_of_mut!((*p).was_keyed).write(false);
            addr_of_mut!((*p).was_live).write(false);
            addr_of_mut!((*p).notices).write(g7250_radio::notice::Notices::new());
            addr_of_mut!((*p).pushed).write(g7250_radio::pushed::Pushed::new());
            addr_of_mut!((*p).tlm_clock).write(g7250_radio::telemetry::TlmClock::new());
            addr_of_mut!((*p).event_batch).write(g7250_radio::pushed::Events::new());
            addr_of_mut!((*p).max_events_us).write(0);
            addr_of_mut!((*p).max_send_us).write(0);
            addr_of_mut!((*p).max_slot_us).write(0);
            addr_of_mut!((*p).max_catchup_us).write(0);
            addr_of_mut!((*p).max_status_keyed_us).write(0);
            addr_of_mut!((*p).safety_tick_us).write(0);
            addr_of_mut!((*p).takeovers).write(0);
            addr_of_mut!((*p).takeover_log).write(g7250_radio::notice::TakeoverLog::new());
            addr_of_mut!((*p).dropped_record).write(0);
            addr_of_mut!((*p).update_in_progress).write(false);
            addr_of_mut!((*p).trial).write(false);
            addr_of_mut!((*p).reset_under_way).write(false);
            addr_of_mut!((*p).last_update_answer).write(None);
            addr_of_mut!((*p).phase_mismatch).write(false);
            addr_of_mut!((*p).notes).write(0);
            addr_of_mut!((*p).port_conflict).write(None);
            addr_of_mut!((*p).takeover_entries).write(heapless::Vec::new());
            addr_of_mut!((*p).hp_gap).write(g7250_radio::session::GapMeter::new());
        }
    }

    /// Fails to compile when a field is added to P2 and not to [`Self::init_at`]: the pattern
    /// names every field, with no `..`.
    #[allow(dead_code)]
    fn _every_field_is_written(s: &Self) {
        let P2 { session: _, setup_first: _, regs: _, rx_cal: _, tx: _, key: _, ddc0: _, seq_status: _, seq7250: _, unasked: _, answer_limits: _, refused: _, status_clock: _, tlm_valid_next: _, link_ok: _, dropped_reg_from_7250: _, dropped_not_owner: _, duc_iq_ignored: _, duc_foreign: _, subnet: _, duc_not_tx: _, gaps_1027: _, gaps_1029: _, duc_stream: _, margin_wait: _, dropped_reg_short: _, was_keyed: _, was_live: _, notices: _, pushed: _, tlm_clock: _, event_batch: _, max_events_us: _, max_send_us: _, max_slot_us: _, max_catchup_us: _, max_status_keyed_us: _, safety_tick_us: _, takeovers: _, takeover_log: _, dropped_record: _, update_in_progress: _, trial: _, reset_under_way: _, last_update_answer: _, hp_gap: _, phase_mismatch: _, notes: _, port_conflict: _, takeover_entries: _ } = s;
    }

    /// Open the P2 sockets (Table B2-1). Port 1028 is never opened (0017).
    pub fn open(chip: &mut Chip) -> Result<(), ChError<embassy_stm32::spi::Error>> {
        for (s, port) in PORTS {
            chip.udp_open(s, port)?;
        }
        Ok(())
    }

    /// `LINK_STATUS` (Table B8-2): [15:0] speed, bit 16 full duplex, bit 17 kept (latched until
    /// the next session), [31:24] refusal reason.
    /// DDC0 is offered: the FPGA bus permit exists and the calibration set holds P-RX-2.
    pub fn ddc0_offered(&self) -> bool {
        g7250_safety::fpga_gate::permit().is_some() && self.rx_cal.is_some()
    }

    /// P-RX-2 of a new calibration set (or none). Calibration writes are refused while a
    /// session runs (A1.12 item 1), so the record changes only between sessions: `streams`
    /// bit 0 and `ddc_rates` (0060 point 2.4).
    /// The stored calibration set `set` (as `SET_CALIBRATION` gave it) is in force: at start and
    /// after every calibration write. Everything the set feeds goes here, so that no use of it can
    /// be left out at one of the two places (fw review F2): P-RX-2 (DDC0, the record's rates) and
    /// P-SEN-1's record fields (0095). The record of the next session carries them
    /// (A1.12 item 3).
    pub fn calibration_changed(&mut self, set: &[u8]) {
        // M4 step 1 (A1.12 item 3; 0094 (b), 0115 (a)): the TX core's calibration and record `tx`
        // bit 4 from the stored set and this build's part of the freeze rule. This build holds
        // no part (g7250_safety::freeze::BUILD_HOLDS; main.rs asserts it), so both stay off
        // whatever the set holds.
        if !self.tx.set_measured(&g7250_radio::calset::measured_of_set(set)) {
            println!("p2: calibration not taken while armed or keyed");
        }
        g7250_radio::record::apply_tx(&mut self.regs.record, self.tx.record_tx_bit1(), self.tx.record_tx_bit4());
        #[cfg(not(feature = "emu-ddc0"))]
        self.set_rx_cal(g7250_radio::calset::rx_cal_of_set(set));
        // The emulator DDC0 build (0134 (a) item 2): its simulated P-RX-2 is a value of the build,
        // never of the set; the set's P-RX-2 is not read.
        #[cfg(feature = "emu-ddc0")]
        self.set_rx_cal(Some(g7250_safety::rx_frame::EMULATOR_PRX2));
        g7250_radio::record::apply_sen(&mut self.regs.record, g7250_radio::calset::record_cal_of_set(set).as_ref());
        // 0095 point 6: SENSOR_VALID's power and supply bits follow the record's constants.
        crate::telemetry::set_p_sen_1(g7250_radio::calset::p_sen_1_of_set(set));
        crate::telemetry::set_p_sen_6(g7250_radio::calset::p_sen_6_of_set(set)); // 0094 point 6, 0102
        // 0085: P-PWR-1 of the set, a drive map per tx_band entry, the band's taken at each key
        // (no P-PWR-1 held: a cap of 0, fail closed; a falling one is not held, 0136 (a)).
        self.key.set_drive_maps(g7250_radio::calset::drive_maps_of_set(set));
        // The rows of Table A3-2 from the set and the build (calset::calibrated_rows_of_set): SWR,
        // PA temperature and supply from the build's P-PWR-2; forward power from P-SEN-1's
        // detector kind with the build's P-PWR-2 and P-PWR-3 (A3.4c); "RF while not keyed" once
        // the set holds P-SEN-1 and P-SEN-3 (A3.9a item 6). Pending in a release but the last.
        self.key.set_calibrated_rows(g7250_radio::calset::calibrated_rows_of_set(set));
        // M4 step 3: the RF-path relays from the set's P-RF-2 and the build's P-RF-3, from an
        // unknown receive state until P-RF-1; none in this build (no P-RF-3), so every key is
        // refused for want of a ready RF path, as before. Calibration changes come only outside a
        // session (57) and unarmed (50), so no edge waits here.
        #[cfg(not(feature = "measurement"))]
        self.key.set_relays(g7250_radio::calset::relays_of_set(set));
        // A measurement build: check 0.7's encoded P-RF-2 and P-RF-3 once built in, the set's
        // held P-RF-2 first (0123 (a)); until then the release route, so none either.
        #[cfg(feature = "measurement")]
        self.key.set_relays(g7250_radio::provisional_rf::relays_of_set(set));
        // 0112: P-PWR-5 of the stored set, for a measurement build's key under the flag.
        #[cfg(feature = "measurement")]
        crate::measurement::set_bias_of_set(set);
    }

    pub fn set_rx_cal(&mut self, cal: Option<g7250_safety::rx_frame::RxCal>) {
        self.rx_cal = cal;
        let rates = self.ddc0_offered().then(|| cal.map_or(0, |c| c.rate_mask()));
        g7250_radio::record::apply_rx(&mut self.regs.record, false, rates);
    }

    pub fn set_link(&mut self, l: g7250_ch394::Link) {
        self.link_ok = l.up && l.mbit_100;
        // LINK_STATUS, bit 17 kept (regmap, host-tested; B2.3-i).
        self.regs.set_link(l.up, l.mbit_100, l.full_duplex);
    }

    /// A General packet of the session with a non-default G7250 port (B2.3, Table B7-1; 0020
    /// §13): the default stays, the request is logged and `LINK_STATUS` bit 17 is set until the
    /// next session. Returns true if the bit was newly set.
    fn foreign_port(&mut self, g: Option<g7250_radio::session::General>) -> bool {
        // A1.3: a port asked onto the management port is a conflict, logged as such once per
        // session, whether or not bit 17 was already set by another port.
        if let (None, Some(at)) = (self.port_conflict, g.and_then(|g| g.mgmt_port_at)) {
            self.port_conflict = Some(at);
            self.notes |= note::PORT_CONFLICT;
        }
        if !self.regs.port_not_honoured(g.is_some_and(|g| g.foreign_port)) {
            return false;
        }
        self.notes |= note::PORT_NOT_HONOURED;
        println!("p2: General packet asks for a non-default port: not honoured, default ports kept (LINK_STATUS bit 17)");
        true
    }

    /// The owner's General packet against discovery byte 21 (B3.8): a mismatch logged once when
    /// it begins, and once when a General packet with the matching bit ends it.
    fn phase_encoding(&mut self) {
        let Some(g) = self.session.general else { return };
        if let Some(m) = g7250_radio::session::encoding_change(self.phase_mismatch, &g) {
            self.phase_mismatch = m;
            self.notes |= if m { note::ENCODING_MISMATCH } else { note::ENCODING_MATCH };
        }
    }

    /// A1.3's conflict of this session: the port field's first General byte ([`note::PORT_CONFLICT`]).
    pub fn port_conflict(&self) -> Option<u8> {
        self.port_conflict
    }

    /// The log entries since the last call ([`note`]).
    pub fn take_notes(&mut self) -> u8 {
        core::mem::take(&mut self.notes)
    }

    /// One copy of the notice to the old owner (A2.4).
    fn send_notice(chip: &mut Chip, n: &mut g7250_radio::notice::Notice) {
        let mut out = [0u8; regmap::MAX_LEN];
        let len = regmap::encode(n.seq, &[(regmap::addr::TX_ARM_STATE, n.value)], &mut out);
        n.sent_one();
        let _ = chip.udp_send(S7250, n.to.0, n.to.1, &out[..len]);
    }

    /// A packet from the old owner that does not make it the owner again (DUC I&Q, a register
    /// packet): within 5 s of the takeover, one copy of the notice, at most once per 100 ms.
    /// Its own limit, apart from the `NOT_OWNER` limit of B8.5 (A2.4, "Notice destination").
    /// The old-owner notice [`P2::duc_iq_cpu`] asked for (net.rs sends it after the read that
    /// held the chip ends; fw-m4's item 3).
    pub fn duc_old_owner(&mut self, chip: &mut Chip, from: Addr, now: u64) {
        self.old_owner_packet(chip, from, now);
    }

    fn old_owner_packet(&mut self, chip: &mut Chip, from: Addr, now: u64) {
        if let Some(n) = self.notices.old_owner_packet(from, now) {
            Self::send_notice(chip, n);
        }
    }

    fn send_regs(&mut self, chip: &mut Chip, to: Addr, pairs: &[Pair]) {
        let t = crate::now();
        Self::send_counted(chip, &mut self.seq7250.owner, to, pairs);
        self.pushed.note(pairs);
        self.max_send_us = self.max_send_us.max(crate::since(t).as_micros());
    }

    /// The periodic telemetry pushes of B9.4: every 1 s a snapshot of every present telemetry
    /// register and `SENSOR_VALID` in one packet, and while transmitting (from the key, its relay
    /// settle and key sequence included, to the unkey) the fast registers every 10 ms
    /// (g7250_radio::telemetry::TlmClock; record field `tlm_rates`).
    fn push_telemetry(&mut self, chip: &mut Chip, now: u64) {
        // Transmitting from the key, its relay settle and key sequence included (0140 point 3:
        // the first fast push within 15 ms of the key; emu ek27 on 5e330be9: 20.418 ms, the rate
        // started at the keyed state at the sequence's end).
        let Some(push) = self.tlm_clock.due(now, self.transmitting()) else { return };
        let Some(dest) = self.session.register_destination() else { return };
        let addrs: &[u16] = match push {
            g7250_radio::telemetry::TlmPush::Snapshot => &g7250_radio::telemetry::SNAPSHOT,
            g7250_radio::telemetry::TlmPush::Fast => &g7250_radio::telemetry::FAST,
        };
        let mut pairs: heapless::Vec<Pair, 4> = heapless::Vec::new();
        for a in addrs {
            if let Some(v) = self.regs.read(*a, &self.tx) {
                let _ = pairs.push((*a, v));
            }
        }
        self.send_regs(chip, dest, &pairs);
    }

    /// `LINK_STATUS`, `WATCHDOG_STATE`, `TX_ARM_TOKEN` and `TX_ARM_STATE` to the owner when their
    /// value in force differs from the last one it was sent (B8.2; Table B8-2 "on change", "on
    /// every change"; radio::pushed). Once per step.
    fn push_changed(&mut self, chip: &mut Chip, now_ms: u64) {
        // STREAM_STATUS from the state every step, with or without a session, so that a read
        // never shows a stale value (a slow link at start reads 8, Table B8-3; B8-SS-d) and a
        // change with no packet of its own is pushed below (B8-SS-c; radio::pushed::TRACKED).
        self.regs.stream_status = self.stream_status();
        if self.session.register_destination().is_none() {
            return;
        }
        let now = [
            (regmap::addr::LINK_STATUS, self.regs.link_status),
            (regmap::addr::TX_ARM_TOKEN, self.tx.token()),
            (regmap::addr::TX_ARM_STATE, self.tx.arm_state_reg()),
            (regmap::addr::WATCHDOG_STATE, self.regs.watchdog_state()),
            (regmap::addr::STREAM_STATUS, self.regs.stream_status),
        ];
        let due = self.pushed.due(&now);
        self.event_batch.add(&due);
        self.flush_events(chip, now_ms);
    }

    /// Event registers to push to the owner (Table B8-2, "on change"), if a session has a register
    /// destination. Out of line: one body for its nine callers (the flash of the T-A3-76 fix).
    #[inline(never)]
    fn event(&mut self, pairs: &[Pair]) {
        if self.session.register_destination().is_some() {
            self.event_batch.add(pairs);
        }
    }

    /// The waiting event pushes as one packet, if the last one went at least 1 ms ago (B9.4;
    /// radio::pushed::Events); otherwise they wait for the next step.
    fn flush_events(&mut self, chip: &mut Chip, now: u64) {
        let Some(dest) = self.session.register_destination() else { return };
        if let Some(p) = self.event_batch.take(now) {
            self.send_regs(chip, dest, &p);
        }
    }

    /// Register packets to a host that is not the owner, on the non-owner counter (B2.7; 0051).
    fn send_regs_other(&mut self, chip: &mut Chip, to: Addr, pairs: &[Pair]) {
        let t = crate::now();
        Self::send_counted(chip, &mut self.seq7250.other, to, pairs);
        self.max_send_us = self.max_send_us.max(crate::since(t).as_micros());
    }

    fn send_counted(chip: &mut Chip, seq: &mut u32, to: Addr, pairs: &[Pair]) {
        let mut out = [0u8; regmap::MAX_LEN];
        for chunk in pairs.chunks(regmap::MAX_PAIRS) {
            let n = regmap::encode(*seq, chunk, &mut out);
            *seq = seq.wrapping_add(1);
            let _ = chip.udp_send(S7250, to.0, to.1, &out[..n]);
        }
    }

    fn arm_ctx(&self) -> ArmContext {
        ArmContext {
            run: self.session.running(),
            watchdog_ok: self.regs.watchdog_effective(),
            in_fault: self.regs.faults.active(),
            inhibit: false,
            ptt_bit: self.session.ptt,
            level1_active: true,
            maintenance: g7250_radio::mgmt::arm_maintenance(self.update_in_progress, self.trial, self.reset_under_way),
            mode_class_declared: self.regs.tx_mode_class != 0,
        }
    }

    /// Facts at a TX request edge (A3.1a). The TX frequency comes from the owner's High
    /// Priority packets (A3.9). `rf_path_ready` is never the board's: it stays `false` here, and
    /// only the key path's relays make the RF path ready once switched and settled
    /// (`KeyPath::key_through_relays`; M4 step 3 point 5). Without relays (this build: no P-RF-3)
    /// every key is refused; with the lock closed it is refused before that.
    fn key_ctx(&self, p: &[u8]) -> KeyContext {
        // The packet's own frequency is applied before its edge (A3.9a item 3).
        let in_range = match Requests::parse(p).duc0 {
            Some(w) => self.key.state_of(g7250_safety::keypath::phase_to_hz(w)).is_some(),
            None => self.key.tx_in_range(),
        };
        KeyContext {
            in_fault: self.regs.faults.active(),
            freq_in_range: in_range,
            rf_path_ready: false,
            encoding_mismatch: self.session.general.is_some_and(|g| !g.phase_word),
            pa_enabled: self.session.general.is_some_and(|g| g.pa_enable),
            mode_class_declared: self.regs.tx_mode_class != 0,
            keyed_by_other: false,
            // 0085: L for the drive cap; the session and built-in tiers here, the per-band C-3
            // tier to be added with P-PWR-1 (per band where needed, HIS-12).
            limit_mw: self.regs.fwd_power_in_force(),
            class: match self.regs.tx_mode_class {
                1 => Some(g7250_safety::limits::ModeClass::Ssb),
                2 | 4 => Some(g7250_safety::limits::ModeClass::CwFm),
                3 => Some(g7250_safety::limits::ModeClass::Am),
                _ => None,
            },
            // 0112: P-PWR-5 of the stored set for a measurement build's key under the flag; a
            // release build has no flag and uses none.
            #[cfg(feature = "measurement")]
            set_bias: crate::measurement::set_bias(),
            #[cfg(not(feature = "measurement"))]
            set_bias: None,
        }
    }

    /// Bring `TX_STATE` up to date and push it to the owner on change (Table B8-2: on every
    /// change). An arm that dropped under a key (Table A3-1) is reported as reason 5.
    fn sync_tx_state(&mut self, chip: &mut Chip, now: u64) {
        // S2 and T3 in force (LIMIT_SWR, LIMIT_PA_TEMP, C-3 tags 9 and 10) into the SWR and
        // temperature rows (T-A3-03); a change only re-applies them.
        self.key.set_limit_overrides(self.regs.s2_in_force(), self.regs.t3_in_force());
        if self.key.keyed().is_some() && self.tx.keyed().is_none() {
            self.key.arm_dropped();
        }
        // The FIFO follows the key: armed for the underflow at a key, emptied at every unkey
        // (B10.5, B10.7); a transmission whose RF the keyer forms takes no I&Q (B10.5b).
        let keyed = self.key.keyed().is_some();
        if keyed != self.was_keyed {
            self.was_keyed = keyed;
            let iq = self.key.duc_iq_in_use();
            let from = self.key.underflow_from(now);
            duc(|f| if keyed { f.key(now, iq, from) } else { f.unkey() });
            // The window and the crest factor's constant envelope start at the keyed edge, which
            // limits_step sees first in the pass (FwdWindows::track_key; fw-m2's K1).
        }
        let v = self.key.tx_state();
        if v != self.regs.tx_state {
            self.regs.tx_state = v;
            self.event(&[(regmap::addr::TX_STATE, v)]);
        }
        // LIMIT_STATUS and TRIP_COUNT are event registers (Table B8-2).
        let (ls, tc) = (self.key.limit_status(), self.key.trips);
        if (ls, tc) != (self.regs.limit_status, self.regs.trip_count) {
            if tc != self.regs.trip_count {
                g7250_board::persist::set_trip_count(tc);
            }
            (self.regs.limit_status, self.regs.trip_count) = (ls, tc);
            self.event(&[(regmap::addr::LIMIT_STATUS, ls), (regmap::addr::TRIP_COUNT, tc)]);
        }
        // SENSOR_VALID is an event register (Table B8-2): pushed on change.
        if self.tlm_valid_next != self.regs.tlm.sensor_valid {
            self.regs.tlm.sensor_valid = self.tlm_valid_next;
            self.event(&[(regmap::addr::SENSOR_VALID, self.tlm_valid_next)]);
        }
        // LIMIT_INHIBIT is an event register (Table B8-2): pushed on change.
        let inh = self.key.limit_inhibit();
        if inh != self.regs.limit_inhibit {
            self.regs.limit_inhibit = inh;
            self.event(&[(regmap::addr::LIMIT_INHIBIT, inh)]);
        }
        // A byte 1443 deferred while keyed applies right after the unkey (0101 point 3).
        if self.key.keyed().is_none() && self.regs.frontend.unkeyed() {
            self.push_frontend();
        }
        // ATU_STATE is an event register (Table B8-2): pushed on every change.
        self.regs.atu_tune = self.key.atu_tune_in_force();
        // ATU_MODE follows the key path (0100: a tuned cycle puts the ATU in line).
        self.regs.atu_mode = self.key.atu_mode(&self.tx);
        // The tuned states are kept per antenna (0103): the one ANT_SELECT holds (0099).
        self.key.set_antenna(self.regs.ant_select as u8);
        let a = self.key.atu_state(&self.tx);
        if a != self.regs.atu_state {
            self.regs.atu_state = a;
            self.event(&[(regmap::addr::ATU_STATE, a)]);
        }
        // The event pushes of this step as one packet, at most one per 1 ms (B9.4).
        self.flush_events(chip, now);
    }

    /// Apply session events: drops (A3.2), session values (A3.6), pushes and counters (B2.7).
    fn events(&mut self, chip: &mut Chip, ev: &[Event], now: u64) {
        let t = crate::now();
        self.events_inner(chip, ev, now);
        self.max_events_us = self.max_events_us.max(crate::since(t).as_micros());
    }

    fn events_inner(&mut self, chip: &mut Chip, ev: &[Event], now: u64) {
        for e in ev {
            if let Event::Ended { .. } = *e {
                // A deferred DDC0 send of the ended session that failed is its loss: counted
                // before the end clears byte 30 bit [0] (fw-m2's N1 on 85e3b57f).
                let _ = chip.complete();
                self.ddc0.failed_sends(chip.accepted_lost(S1035), chip.sends[S1035 as usize]);
            }
            // DDC0: the partial packet at every end, the 1035 counter as B2.7 says.
            self.ddc0.session_event(e);
            match *e {
                Event::Ended { owner, reason } => {
                    // The next owner gets the session-start pairs first (radio::pushed).
                    self.pushed.session_end();
                    self.tlm_clock.stop();
                    self.event_batch.session_end();
                    let drop = match reason {
                        EndReason::Stop => EndDrop::Reason(DropReason::RunCleared),
                        EndReason::Watchdog => EndDrop::Reason(DropReason::Watchdog),
                        // A takeover drops with TAKEOVER also while not armed (A2.4 step 1).
                        EndReason::Takeover => EndDrop::Takeover,
                        EndReason::LinkDown => EndDrop::Reason(DropReason::LinkDown),
                    };
                    let mut rf = crate::BoardRf;
                    // The shared session-end steps (regmap::end_session, host-tested).
                    regmap::end_session(&mut self.regs, &mut self.tx, &mut self.key, drop, &mut rf);
                    self.was_keyed = false;
                    duc(|f| f.unkey());
                    if reason == EndReason::Takeover {
                        // The first of the three copies now; the others from tick, so that the
                        // new session does not wait for them (A2.4 step 1).
                        // A notice per old owner: a second takeover within 5 s does not end
                        // the first old owner's ("Notice to every old owner").
                        let to = self.session.ended_destination.unwrap_or(owner);
                        let (n, ended) = self.notices.start(to, owner, self.tx.arm_state_reg(), self.seq7250.owner, now);
                        Self::send_notice(chip, n);
                        if let Some(e) = ended {
                            println!("p2: takeover notice to {}:{} ended early: {} old owners within 5 s", crate::net::ip_str(e.0).as_str(), e.1, g7250_radio::notice::SLOTS);
                        }
                        self.takeovers += 1;
                    }
                    // B2.7 (Event::restarts_counters, host-tested): after the takeover notice
                    // above took the old owner's 7250 counter.
                    if e.restarts_counters() {
                        self.seq_status = 0;
                        self.seq7250.session_reset();
                    }
                    // A takeover is logged once with its new owner, at most once per second per
                    // pair (A2.4).
                    if reason != EndReason::Takeover {
                        println!("p2: session of {}:{} ended ({:?})", crate::net::ip_str(owner.0).as_str(), owner.1, reason);
                    }
                }
                Event::Started { owner, restart, takeover, same_host } => {
                    self.unasked.session_started();
                    // RX-side register settings (0099): kept for the same host and a takeover.
                    self.regs.session_start(same_host, takeover);
                    // 0100 point 5: bypass when another host starts the next session; the same
                    // host and a takeover keep the mode.
                    if !same_host && !takeover {
                        self.key.atu_mode_default();
                    }
                    // RX-side front end (0101): kept for the same host and a takeover.
                    self.regs.frontend.session_start(same_host, takeover);
                    self.gaps_1027.session_start();
                    self.gaps_1029.session_start();
                    // Bit 17 is latched until the next session (Table B8-2); the start pushes
                    // below carry the value for this session's General packet.
                    self.regs.link_session_start();
                    self.port_conflict = None;
                    self.foreign_port(self.session.general);
                    // B3.8: judged afresh for each session.
                    self.phase_mismatch = false;
                    self.phase_encoding();
                    // Counters restart at a start by a host other than the last owner (B2.7); a
                    // stop and a takeover have reset them already.
                    if e.restarts_counters() {
                        self.seq_status = 0;
                        self.seq7250.session_reset();
                    }
                    self.regs.watchdog_written = self.session.general.map(|g| g.timer);
                    self.status_clock.start(now);
                    // The new owner's set-up packets apply now (B5.1a item 2): PA enable from its
                    // General packet, if any (after a takeover by a High Priority packet alone it
                    // stays cleared, A3.6a), and its DUC-specific settings.
                    let mut rf = crate::BoardRf;
                    let pa = self.session.general.is_some_and(|g| g.pa_enable);
                    self.key.pa_enable(pa, &mut self.tx, &mut rf);
                    if let Some((d, clamped)) = self.session.duc_setup.take() {
                        self.key.set_duc(d, clamped);
                        log_clamped(clamped);
                    }
                    self.regs.tx_state = self.key.tx_state();
                    // The new owner gets no notice of its own any more (it owns the radio).
                    self.notices.owner(owner);
                    if takeover {
                        self.log_takeover(owner, now);
                    } else {
                        println!("p2: session of {}:{} started{}", crate::net::ip_str(owner.0).as_str(), owner.1, if restart { " (restart)" } else { "" });
                    }
                    let Some(dest) = self.session.register_destination() else { continue };
                    let pairs = self.regs.session_start_pairs(&self.tx);
                    self.send_regs(chip, dest, &pairs);
                    self.tlm_clock.start(now);
                    // The unasked record, once per session, if the set-up had a General packet
                    // (B4.4 item 2), at most once per 1 s per destination.
                    if self.session.general.is_some() {
                        self.unasked.mark_due();
                    }
                }
                Event::Refused { from } => {
                    if let Some(p) = self.refused.answer(from, now, self.regs.link_status) {
                        self.send_regs_other(chip, from, &p);
                    }
                }
            }
        }
    }

    /// After a tick: one more part of the unasked record, only if the record is late (its first
    /// part `unasked::WINDOW_MS` ago), so that every part goes within 50 ms of the first (0059).
    /// True if a part went: the net loop reads 1027 and calls again, so that at most one part
    /// goes between two reads of 1027 (0054).
    pub fn record_catch_up(&mut self, chip: &mut Chip, now: u64) -> bool {
        match self.unasked.catch_up(self.session.register_destination(), now) {
            Some(p) => {
                let t = crate::now();
                self.send_record_part(chip, p);
                let us = crate::since(t).as_micros();
                self.max_catchup_us = self.max_catchup_us.max(us);
                crate::net::pass_part(g7250_radio::mgmt::STEP_CATCHUP, us);
                true
            }
            None => false,
        }
    }

    /// A record is being sent in parts: the net loop then leaves management requests (which may
    /// write flash for a long time) in their socket until it is done (0059: 50 ms).
    pub fn record_pending(&self) -> bool {
        self.unasked.pending()
    }

    /// The tick must run every pass (2 ms at most apart): a session runs (status packet every
    /// 50 ms, session watchdog, key path and keyed timeout, DUC), the record goes out in parts,
    /// or a takeover notice is still being repeated. Otherwise the tick has nothing to do and
    /// the net loop may sleep longer.
    /// The DRDY reader still on also needs it: the tick stops it and clears the ring after a
    /// session end, so no sample from before the end goes out in a later session.
    /// The sensors are read every read period, session or not (telemetry::regular_reads).
    pub fn sensors_regular(&self) -> bool {
        g7250_radio::telemetry::regular_reads(self.tx.calibrated(), self.tx.measurement_active(), self.key.limits.rf_not_keyed_row().is_some())
    }

    /// With an owner: when the next status packet is due, µs, every 1 ms while keyed (2 ms beside a
    /// DUC stream, as status_pass last judged it; 0152 (b1)) and every 50 ms otherwise (B9.4; the net task wakes then, telemetry::StatusClock::next_due_us).
    /// `None` without an owner. Unkeyed too: the 2 ms tick alone let the 50 ms packet go up to 2 ms
    /// late (emu ek23 on b95e09d2: 51.013 ms against T-B9-01's 51.002 ms).
    pub fn status_due_us(&self) -> Option<u64> {
        self.session.owner().is_some().then(|| self.status_clock.next_due_us(self.transmitting()))
    }

    /// "While transmitting" for the status rate (B9.4): from the key, its relay settle and key
    /// sequence included, to the unkey (0139 point 3; KeyPath::keyed_or_keying).
    pub(crate) fn transmitting(&self) -> bool {
        self.was_keyed || self.key.keyed_or_keying()
    }

    pub fn needs_tick(&self) -> bool {
        self.session.running() || self.record_pending() || self.notices.any() || self.event_batch.waiting() || crate::rx::on()
    }

    /// One part of the unasked record (registers `at..end`, ascending address). Each part takes
    /// the next number of the session counter (B2.7): numbers increase, with gaps where other
    /// pushes to that destination went between (0059).
    fn send_record_part(&mut self, chip: &mut Chip, p: g7250_radio::unasked::Part) {
        let mut pairs: heapless::Vec<Pair, { g7250_radio::unasked::PART }> = heapless::Vec::new();
        for (k, &v) in self.regs.record[p.at..p.end].iter().enumerate() {
            let _ = pairs.push(((p.at + k) as u16, v));
        }
        self.send_regs(chip, p.dest, &pairs);
    }

    /// The takeover log: at most one entry per second per pair of hosts, with the number of
    /// takeovers between this pair since its last entry (A2.4; ping-pong).
    fn log_takeover(&mut self, new: Addr, now: u64) {
        let Some(old) = self.notices.latest() else { return };
        // At most one entry per second per pair, with the count (g7250_radio::notice::TakeoverLog).
        if let Some(skipped) = self.takeover_log.takeover(old, new, now) {
            println!(
                "p2: takeover: session of {}:{} taken over by {}:{} ({} more takeovers of this pair since the last entry)",
                crate::net::ip_str(old.0).as_str(),
                old.1,
                crate::net::ip_str(new.0).as_str(),
                new.1,
                skipped
            );
            // And the same entry in the log READ_LOG reads (A2.4; A1.7), written by net.rs.
            let _ = self.takeover_entries.push((old, new, skipped));
        }
    }

    /// The takeover entries waiting for the log (A2.4), oldest first.
    pub fn take_takeover_entries(&mut self) -> heapless::Vec<(Addr, Addr, u32), 4> {
        core::mem::take(&mut self.takeover_entries)
    }

    /// `STREAM_STATUS` now (Table B8-3, with its reason order).
    fn stream_status(&self) -> u32 {
        use g7250_radio::stream;
        let i = stream::DdcInputs {
            link_ok: self.link_ok,
            running: self.session.running(),
            general: self.session.general,
            ddc: self.session.ddc,
            rates: self.regs.record[0x10] as u8,
            // DDC0 needs the FPGA bus, closed until its timing is cleared (fpga_gate), and
            // P-RX-2 in the calibration set (0042; 0060): reason 2 until then.
            ddc0_built: self.ddc0_offered(),
            update: self.update_in_progress,
            keyed_beside_duc: self.keyed_beside_duc(),
            keyed_max_ksps: g7250_radio::ddc::DDC0_KEYED_MAX_KSPS,
            // Reason 16 (0144): the set-up the session asks for waits for the safe state, from
            // the packet that brings it (cnc's update_stream_status) to the pass that writes it.
            setup_waits: self.ddc0.waits_for_safe_state(g7250_radio::ddc::asked(self.session.ddc, self.session.ddc0_word, self.regs.record[0x10] as u8), self.rf_safe()),
            // Reason 17 (0148 (c)): judged at the tick (margin_wait_tick), read here.
            duc_margin_wait: self.margin_wait.on(),
        };
        let duc = stream::duc0(&stream::DucInputs {
            update: self.update_in_progress,
            running: self.session.running(),
            link_ok: self.link_ok,
            general: self.session.general,
            eer: self.key.duc().eer,
            tx_implemented: g7250_safety::tx::TX_IMPLEMENTED,
            // 0124 (a): under the measurement flag DUC0 runs as if calibrated (record bit 4 stays 0).
            tx_calibrated: self.tx.calibrated() || self.measurement_flag(),
            rate_ok: self.key.duc().rate_ok,
            bits_ok: self.key.duc().bits_ok,
        });
        let wb = stream::WbInputs { link_ok: self.link_ok, running: self.session.running(), update: self.update_in_progress, general: self.session.general, offered: WB_OFFERED };
        let mic = stream::microphone(self.update_in_progress, self.session.running(), self.link_ok);
        stream::register(stream::ddc0(&i), duc, mic, stream::wideband(&wb))
    }

    /// The measurement flag is set (0105): only a measurement build has one; a release build
    /// never (0124 (a): it then counts as tx bit 4 for the owner's DUC I&Q only).
    fn measurement_flag(&self) -> bool {
        #[cfg(feature = "measurement")]
        {
            self.tx.measurement_active()
        }
        #[cfg(not(feature = "measurement"))]
        {
            false
        }
    }

    /// The measurement flag cleared (0124 (a)): the DUC FIFO is emptied, and the owner's I&Q is
    /// discarded again (duc_not_tx).
    #[cfg(feature = "measurement")]
    pub fn measurement_flag_cleared(&mut self) {
        duc(|f| f.unkey());
    }

    /// Recompute `STREAM_STATUS` and push it to the owner on change (B8.2; Table B8-3).
    fn update_stream_status(&mut self, chip: &mut Chip) {
        let v = self.stream_status();
        if v != self.regs.stream_status {
            self.regs.stream_status = v;
            if let Some(dest) = self.session.register_destination() {
                self.send_regs(chip, dest, &[(regmap::addr::STREAM_STATUS, v)]);
            }
        }
    }

    /// `UPDATE_BEGIN` accepted (A1.8; 0022 §10): the session ends (an arm drops with
    /// `MAINTENANCE`), streams stop, and from now on until a restart no session starts.
    pub fn enter_update(&mut self, now: u64) {
        let mut rf = crate::BoardRf;
        self.was_keyed = false;
        duc(|f| f.unkey());
        if let Some(owner) = self.session.owner() {
            // MAINTENANCE (A1.8; regmap::end_session, host-tested).
            regmap::end_session(&mut self.regs, &mut self.tx, &mut self.key, EndDrop::Reason(DropReason::Maintenance), &mut rf);
            println!("p2: session of {}:{} ended (firmware update)", crate::net::ip_str(owner.0).as_str(), owner.1);
        } else {
            // No session: the arm and the key path only (no session values to return, and no
            // new token from a session end, as before).
            let _ = self.tx.drop(DropReason::Maintenance, &mut rf);
            self.key.arm_dropped();
            self.key.session_end();
            self.regs.tx_state = self.key.tx_state();
        }
        self.session = Session::new();
        self.update_in_progress = true;
        self.regs.stream_status = self.stream_status();
        let _ = now;
    }

    /// `FRONTEND_STATE` is an event register (0101): pushed to the owner on a change, once group 6
    /// is present.
    fn push_frontend(&mut self) {
        if !self.regs.frontend.present() {
            return;
        }
        self.event(&[(regmap::addr::FRONTEND_STATE, self.regs.frontend.state())]);
    }

    /// A C&C packet on 1024 (General), 1025, 1026 or 1027.
    /// B11.15: from outside the radio's own subnet it is discarded first, counted, before anything
    /// sees it (the update answer, the session, the key path).
    pub fn cnc(&mut self, chip: &mut Chip, from: Addr, kind: CnC, p: &[u8], now: u64) {
        if !self.subnet.admit(kind as usize, from) {
            return;
        }
        if self.update_in_progress {
            // No session during an update; a run request is answered with STREAM_STATUS
            // reason 10, at most once per 100 ms (A1.8; T-A1-23).
            if kind == CnC::HighPriority && p.len() > 4 && p[4] & 0x01 != 0 && self.last_update_answer.is_none_or(|t| apart(t, now, 100)) {
                self.last_update_answer = Some(now);
                let pairs = [(regmap::addr::STREAM_STATUS, self.stream_status())];
                self.send_regs_other(chip, from, &pairs);
            }
            return;
        }
        // B11.3: a packet shorter than its [P2] length is discarded whole, before the session, the
        // key path, the DUC settings or the gap counter sees it; counted in `short_discarded`.
        if self.session.discard_short(kind, p) {
            return;
        }
        // B5.8: a packet on a link that is down (or below 100 Mbit/s) first ends the running
        // session, before the High Priority order filter or anything else acts on it (fw-m4 on
        // 73a5ed6f: after a CH394 reset the first pass read the owner's packet before its tick,
        // with the session still running). Session::on_cnc ends it too, for its own callers.
        self.end_if_link_down(chip, now);
        let first_general = kind == CnC::General && self.session.owner() == Some(from);
        // The owner's High Priority packet while its session runs, before the session layer
        // (session::hp_before_session; B11.6a, B5.6; 0108 (a)): a stop goes through the order
        // filter with PTT and CWX at 0, its other fields not applied, and on to the session only
        // if acted on; a run packet that the filter discards goes to the key path alone. Either
        // is counted for the 1027 gaps here (one that goes on is counted with the owner's packets
        // below, and a stop acted on leaves no owner).
        if kind == CnC::HighPriority && self.session.running() && self.session.owner() == Some(from) && p.len() >= kind.min_len() {
            let stop = p[4] & 0x01 == 0;
            let ctx = self.key_ctx(p);
            let mut rf = crate::BoardRf;
            let goes_on = g7250_radio::session::hp_before_session(&mut self.key, &mut self.tx, &ctx, &mut rf, p, now);
            if stop || !goes_on {
                self.gaps_1027.on(u32::from_be_bytes([p[0], p[1], p[2], p[3]]));
            }
            if !goes_on {
                self.sync_tx_state(chip, now);
                return;
            }
        }
        let ev = self.session.on_cnc(from, kind, p, now, self.link_ok);
        // The status of a new session is part of its start pushes; compute it first.
        self.regs.stream_status = self.stream_status();
        self.events(chip, &ev, now);
        self.update_stream_status(chip);
        if self.session.owner() == Some(from) {
            // The session's start packet included: it sets the start (B11.6). A short packet is
            // discarded whole (B11.3) and not counted.
            if let (CnC::HighPriority, true, [a, b, c, d, ..]) = (kind, p.len() >= kind.min_len(), p) {
                self.gaps_1027.on(u32::from_be_bytes([*a, *b, *c, *d]));
            }
            let mut rf = crate::BoardRf;
            match kind {
                CnC::HighPriority if self.session.running() => {
                    let ctx = self.key_ctx(p);
                    // Byte 1443, the step attenuator (0101), first, then the request edge (A3.9a
                    // item 3): to the nearest P-RF-4 step; an RF-path change, deferred while keyed,
                    // in a gap between CW elements it ends the hang delay (reason 6) and applies,
                    // during a relay wait it refuses the waiting edge and applies (Table B7-2; A3.9,
                    // A3.4d); ignored until P-RF-4 is set. The chain B write is the board's.
                    let (_, fe_changed) = g7250_radio::frontend::high_priority(&mut self.regs.frontend, &mut self.key, p, now, &mut self.tx, &ctx, &mut rf);
                    // A3.6 "Stall while keyed" (0147 (b)): the key path's stamps, atomics only.
                    crate::backstop::stamp_key(self.key.last_hp_ms(), self.key.keyed_or_keying(), self.regs.keyed_timeout_ms);
        self.note_live();
                    if fe_changed {
                        self.push_frontend();
                    }
                }
                CnC::DucSpecific => {
                    log_clamped(self.key.on_duc_specific(p));
                }
                CnC::General => {
                    let on = self.session.general.is_some_and(|g| g.pa_enable);
                    self.key.pa_enable(on, &mut self.tx, &mut rf);
                }
                _ => {}
            }
            self.sync_tx_state(chip, now);
            // EER (DUC0 reason 12) is in force only once the key path applied the packet.
            self.update_stream_status(chip);
        }
        if kind == CnC::General && self.session.owner() == Some(from) {
            self.phase_encoding();
        }
        if kind == CnC::General && self.session.owner() == Some(from) && self.foreign_port(self.session.general)
            && let Some(dest) = self.session.register_destination() {
                let p = [(regmap::addr::LINK_STATUS, self.regs.link_status)];
                self.send_regs(chip, dest, &p);
            }
        if first_general
            && let Some(g) = self.session.general {
                self.regs.watchdog_written = Some(g.timer);
                // The unasked record at the owner's first General packet of the session
                // (B4.4 item 2), if not sent at the start: from the next tick.
                self.unasked.mark_due();
            }
    }

    /// A datagram on 7250 (B8).
    pub fn register_packet(&mut self, chip: &mut Chip, from: Addr, p: &[u8], now: u64) {
        // The subnet, Table B11-1 and B8.5, the old owner's notice and the register map:
        // g7250_radio::regport (host-tested). The session is only read there: a register packet
        // never starts, takes over or feeds a session (B4.5).
        let mut rf = crate::BoardRf;
        let arm = self.arm_ctx();
        let class = self.regs.tx_mode_class;
        let kctx = self.key_ctx(&[]);
        let mut d = g7250_radio::regport::Dispatch { session: &self.session, subnet: &mut self.subnet, notices: &mut self.notices, regs: &mut self.regs, tx: &mut self.tx, rf: &mut rf, path: &mut self.key, arm, key: kctx, busy: self.update_in_progress };
        let (owner, ans) = match d.receive(from, p, now, |n| Self::send_notice(chip, n)) {
            g7250_radio::regport::Received::Outside => return,
            g7250_radio::regport::Received::Short => {
                self.dropped_reg_short += 1;
                return;
            }
            g7250_radio::regport::Received::From7250 => {
                self.dropped_reg_from_7250 += 1; // another G7250
                return;
            }
            g7250_radio::regport::Received::Handled { owner, ans } => {
                // A TX_ARM write may have armed (the only arm: regmap's TX_ARM, on port 7250).
                self.note_live();
                (owner, ans)
            }
        };
        // An accepted FAULT_CLEAR (A3.5 "Clearing"): the board's latch clears with the same rule;
        // the registers then follow it (sync_faults pushes the change).
        // The same judgement of which conditions are gone as the register map made (PA_OVERTEMP
        // below T4 minus the hysteresis included), so an answered clear is the latch's clear.
        if let Some(fc) = self.regs.fault_cleared.take() {
            if crate::fault::clear(fc.value, fc.now_ms, |c| fc.gone(c)) {
                crate::fault::note_cleared(fc.value);
            }
            self.sync_faults(chip, now);
        }
        // A mode class change while keyed unkeys first (A3.9c); a disarm under a key is reason 5.
        if self.regs.tx_mode_class != class {
            self.key.mode_class_changed(&mut self.tx, &mut rf);
        }
        self.sync_tx_state(chip, now);
        let r = g7250_radio::regport::route(&self.session, &mut self.refused, &mut self.answer_limits, owner, from, &ans, self.link_ok, self.regs.link_status, now);
        if let Some(p) = r.extra {
            self.send_regs_other(chip, from, &p);
        }
        match r.dest {
            g7250_radio::regport::Dest::Nothing => {}
            g7250_radio::regport::Dest::DropRecord => self.dropped_record += 1,
            g7250_radio::regport::Dest::DropNotOwner => self.dropped_not_owner += 1,
            g7250_radio::regport::Dest::Owner(to) => self.send_regs(chip, to, &ans.pairs),
            g7250_radio::regport::Dest::Other(to) => self.send_regs_other(chip, to, &ans.pairs),
        }
    }

    /// Call every few ms: watchdog and link (B5.6, B5.8), High Priority status (B9.2).
    pub fn tick(&mut self, chip: &mut Chip, now: u64) {
        if let Some(e) = self.session.tick(now, self.regs.watchdog_effective(), self.link_ok) {
            self.events(chip, &[e], now);
            self.update_stream_status(chip);
        }
        // The unasked record of B4.4 item 2, one pass after the session start or first General.
        // One part per tick. If a long step held the loop, the net loop sends the rest at once
        // with record_catch_up, one part at a time with a read of 1027 between (0059; B2.3 "High
        // Priority bursts", 0054).
        if let Some(p) = self.unasked.tick(self.session.register_destination(), now) {
            self.send_record_part(chip, p);
        }
        // The second and third copy of the takeover notice, about 10 ms apart (A2.4 step 1).
        self.notices.due(now, |n| Self::send_notice(chip, n));
    }

    /// The key path's part of the tick (proposal item 3 on emu's prove run on 3e99a61f: the
    /// tick, up to 1983 us as one stretch, held 1027 over the 2 ms bound with no DUC stream): the
    /// keyed timeout and TX time, and the relays. net.rs runs it after the tick's sends, with a
    /// check of 1027 before and after (0054).
    pub fn tick_key(&mut self, chip: &mut Chip, now: u64) {
        // 0132 (gate review 166 F1 on 6e2488be): the safety tick runs from any check, so after a
        // CH394 reset it can come before the pass's p2.tick; a running session on the down link
        // ends here first, before tick_key's or tick_limits' TX state and stream status pushes.
        self.end_if_link_down(chip, now);
        // The safety tick's time (P2::safety_tick_due, safety_wake_us): taken here, before the key
        // path's tick polls the unkey's RF gone, not at tick_limits' end. Taken there, an RF-gone
        // time that fell between this poll and tick_limits' end (about 0.5 ms) counted as judged
        // by a tick that had polled before it, so no check made the tick due again and the sleep
        // set no wake: RF gone 2 ms late, at the next status packet (emu's T-A3-76 on f43176d2,
        // 103 of 1005 unkeys over t_step, the longest 2.27 ms with the net task otherwise idle).
        self.safety_tick_us = crate::now().as_micros();
        // Keyed timeout, CWX cap, maximum TX time, hang delay (B10.5, B10.5a, B10.5b, Table A3-2).
        let mut rf = crate::BoardRf;
        let max_tx_ms = self.regs.tx_time_in_force();
        // 0105 item 5: the provisional maximum continuous TX time under the measurement flag.
        #[cfg(feature = "measurement")]
        let max_tx_ms = if self.tx.measurement_active() { max_tx_ms.min(g7250_safety::limits::Thresholds::PROVISIONAL_MAX_TX_MS) } else { max_tx_ms };
        // B10.5 (spec c2232be0; gate 349 N1, gate 350 N1): before the keyed timeout acts, port
        // 1027's socket is asked; a datagram held there waits for its read (the owner's or not),
        // at most session::KEYED_TIMEOUT_HELD_MS.
        let kt = g7250_radio::session::keyed_timeout_in_force(self.regs.keyed_timeout_ms, self.key.keyed_or_keying(), now, self.key.last_hp_ms(), || {
            chip.rx_pending(1 << S1027).is_ok_and(|m| m != 0)
        });
        let mut changed = self.key.tick(now, kt, max_tx_ms, &mut self.tx, &mut rf);
        // M4 step 3 point 3: the relays in time every pass (pending commands, RF gone, a waiting
        // edge keyed once settled or refused at the bound); a no-op without relays (this build).
        let kctx = self.key_ctx(&[]);
        changed |= self.key.poll_relays(now, &mut self.tx, &kctx, &mut rf);
        // A3.6 "Stall while keyed" (0147 (b)): the key path's stamps after its tick (a key that
        // landed or an unkey), atomics only.
        crate::backstop::stamp_key(self.key.last_hp_ms(), self.key.keyed_or_keying(), self.regs.keyed_timeout_ms);
        self.note_live();
        if changed {
            self.sync_tx_state(chip, now);
            self.update_stream_status(chip);
        }
    }

    /// The radio became armed or keyed since the last call: the limits gap's live edge
    /// (telemetry::live_edge; gate 602 N2). Called where either can rise: after each key path
    /// stamp (High Priority packet, tick_key, rf_off_pass) and after a register write on 7250 (the
    /// arm). Out of line: four callers.
    #[inline(never)]
    fn note_live(&mut self) {
        let live = self.tx.state() != g7250_safety::tx::ArmState::Disarmed || self.key.keyed_or_keying();
        if live && !self.was_live {
            crate::telemetry::live_edge();
        }
        self.was_live = live;
    }

    /// A CH394 reset is about to start (net.rs before_chip_reset): the link is taken as down and a
    /// running session ends now, before the reset, as at a link loss (B5.8, 0132); the loop's link
    /// check brings the link up again after it.
    pub fn end_for_chip_reset(&mut self, chip: &mut Chip, now: u64) {
        self.set_link(g7250_ch394::Link { up: false, mbit_100: false, full_duplex: false });
        self.end_if_link_down(chip, now);
    }

    /// B5.8, 0132: a running session ends on a link that is down (or below 100 Mbit/s) before
    /// anything else acts or sends (fw-m4 on 73a5ed6f: after a CH394 reset the first pass read the
    /// owner's packet before its tick; gate review 166 F1: the safety tick could push before it).
    /// The first statement of P2::cnc after its short-packet discard, and of P2::tick_key.
    fn end_if_link_down(&mut self, chip: &mut Chip, now: u64) {
        if !self.link_ok
            && let Some(e) = self.session.end_on_link_down()
        {
            self.events(chip, &[e], now);
        }
    }

    /// Whether the safety tick is due at `now_us` (session::SAFETY_TICK_DUE_US since the last
    /// one ended): net.rs read_hp_drained then runs tick_key and tick_limits, each with a check
    /// after it (A3.10; T-A3-81).
    /// A net task sleep's deadline `due_us`, brought forward to a pending unkey's RF-gone time (now
    /// if it has passed unjudged) and to a key's settle end (session::sleep_bound_us; T-A3-76 on
    /// 0b86cc4f and on 987f7d80).
    pub fn sleep_bound_us(&self, due_us: u64, now_us: u64) -> u64 {
        g7250_radio::session::sleep_bound_us(due_us, now_us, self.safety_tick_us, crate::unkey_gone_due_us(), crate::key_due_us())
    }

    pub fn safety_tick_due(&self, now_us: u64) -> bool {
        g7250_radio::session::safety_tick_due(now_us, self.safety_tick_us, self.safety_due_us())
    }

    /// The time the safety tick is due at besides its 2 ms, µs: a pending unkey's RF-gone time
    /// (T-A3-76), else the keyed timeout's own time (gate's j3 on T-A3-81 (a)). One at a time:
    /// while an unkey waits for RF gone the keyed timeout has nothing left to unkey, so its time
    /// never needs judging then. Out of line: inlined at its two callers in the net task's loop it
    /// cost about 1 KiB (db0449a9: +1120 bytes of flash).
    #[inline(never)]
    pub fn safety_due_us(&self) -> Option<u64> {
        crate::unkey_gone_due_us().or_else(|| g7250_radio::session::keyed_timeout_due_us(self.key.keyed_or_keying(), self.key.last_hp_ms(), self.regs.keyed_timeout_ms))
    }

    /// The DUC's and the limits' part of the tick, one stretch, in the order emu ek26 asks: the
    /// DUC takes its samples, then the silence check and t_blank's start, then the limits and the
    /// sensors; then the underrun, the TX state and the stream status, and the keyed pause's
    /// drain. net.rs runs it after [`P2::tick_key`], with a check of 1027 before and after.
    pub fn tick_limits(&mut self, chip: &mut Chip, now: u64) {
        let mut rf = crate::BoardRf;
        let mut changed = false;
        // The DUC takes its samples while keyed; unkeyed, old I&Q ages out (B10.7). The underrun
        // check needs the underrun time of the calibration set (P-TIM-2), none in this build.
        // Before the silence check and the limits below, so that they see the samples the DUC
        // took up to now, a refill of the FIFO included (emu ek26 on 7b0495ca, T-A3-73: taken
        // after the check, the refill counted only a pass later and fault 10 came 1 ms after it).
        // Samples taken here may come before limits_step's track_key sees a keyed edge (a key from
        // a High Priority packet sets `was_keyed` in cnc's sync_tx_state before the tick): the
        // window still starts at the key, since FwdWindows::window takes only bins from key_ms
        // on (K1; fw-m2's C1 on 5e330be9).
        let keyed = self.was_keyed;
        // A3.4c: every sample fed to the DUC goes into the crest factor: the host's I&Q as the
        // DUC takes them (zeros while the FIFO is empty), or, for the keyer's CW waveform and the
        // tune carrier, their constant envelope, on or off in a CW gap.
        let iq = self.key.duc_iq_in_use();
        let envelope_on = self.key.envelope_on();
        let since = duc(|f| {
            if keyed {
                crate::telemetry::fwd_window(|w| {
                    if iq {
                        f.consume_into(now, Some(w));
                    } else {
                        f.consume(now);
                        w.constant(now, envelope_on);
                    }
                });
            } else {
                f.idle(now);
            }
            f.underflow_since()
        });
        // The sensor limits of Table A3-2 (telemetry.rs; inert while their values are pending).
        // With DUC I&Q, RF is commanded only up to the last non-zero sample the DUC took (A3.9a
        // item 6): silent when none came in the last millisecond.
        let (iq_silent, last_nonzero) = duc(|f| (f.silent_since(now.saturating_sub(1)), f.last_nonzero_ms()));
        // With DUC I&Q, commanded RF ended at the last non-zero sample: t_blank counts from there
        // (A3.9a item 6; T-A3-57).
        if let (true, Some(t)) = (iq_silent, last_nonzero) {
            self.key.iq_rf_ended(t);
        }
        let (lim_changed, tlm) = crate::telemetry::limits_step(&mut self.key, &mut self.tx, now, iq_silent, &mut rf);
        changed |= lim_changed || tlm.valid_changed(&self.regs.tlm);
        // TLM_* are read from here; SENSOR_VALID is pushed by sync_tx_state when it changes.
        let valid_before = self.regs.tlm.sensor_valid;
        self.regs.tlm = g7250_radio::telemetry::Registers { sensor_valid: valid_before, ..tlm };
        self.tlm_valid_next = tlm.sensor_valid;
        if let Some(u) = self.tx.underrun_ms() {
            changed |= self.key.underrun(now, since, u, self.regs.keyed_timeout_ms, &mut self.tx, &mut rf);
        }
        if changed {
            self.sync_tx_state(chip, now);
            // DUC settings deferred while keyed apply at the unkey (EER: DUC0 reason 12).
            self.update_stream_status(chip);
        }
        // Reason 17 (0148 (c)): the DUC FIFO against the slot's margin while DDC0 waits keyed
        // beside a DUC stream, before the status is computed.
        self.margin_wait_tick(now);
        // DDC0 reason 15 comes and goes with the key and the mode (0142), reason 16 with the arm
        // and the key while a new set-up waits (0144), reason 17 with the DUC FIFO (0148 (c)):
        // pushed on change.
        self.update_stream_status(chip);
        // The keyed pause (0142): started, and the reader stopped, from the tick as soon as the
        // status says reason 15, ended at the first DDC0 pass without it; no packet, so nothing
        // over the network bus and no read bound touched. The slot may never come beside a keyed
        // DUC stream (only after a check that found 1029 empty): emu's prove run on 3e99a61f
        // showed the pause never started in Ddc0, the ring full of samples from the key went out
        // as 8 packets after the unkey, and the rest as a loss of 1790 numbers.
        if self.ddc0.paused() || g7250_radio::ddc::keyed_pause(self.regs.stream_status as u8) {
            self.ddc0_pass(chip, 0);
        } else if self.keyed_beside_duc() && self.regs.stream_status as u8 == g7250_radio::stream::RUNNING {
            // Keyed beside a DUC stream at or below ddc0_keyed_max, DDC0 waiting for 0145 (c)'s
            // slot: the ring keeps its newest samples, what it cannot keep is an unintended loss
            // as it happens (B10.7 item 1; Ddc0::wait_drop). The slot still takes packets when
            // the FIFO's margin allows.
            // SAFETY: the tick is the ring's only consumer (as ddc0_pass).
            let _ = unsafe { self.ddc0.wait_drop(&crate::rx::RING) };
        }
        // The stamp for A3.6 "Stall while keyed" (0147 (b): the limits' tick, atomics only). The
        // safety tick's own time is taken at tick_key's start.
        crate::backstop::stamp_tick();
    }

    /// The tick's sends: the High Priority status packet when due (B9.4) and the pushes of the
    /// status registers and the telemetry (B8.2). net.rs runs them right after each
    /// [`P2::tick`], with a check of 1027 and 1029 between the two and after them, so the tick's
    /// state work and its sends are two stretches between checks, not one (0054 item 2, 0141;
    /// emu's T-B10-55 run on 1c2f46b2: step_tick_us 1913 with no check inside). They come after
    /// the session tick of the same pass, which ends a session first (0132).
    pub fn tick_sends(&mut self, chip: &mut Chip, now: u64) {
        self.status_pass(chip);
        // The status registers changed since the owner last got them (B8.2; radio::pushed).
        self.push_changed(chip, now);
        self.push_telemetry(chip, now);
    }

    /// The DDC0 slot (B6): one packet at most (ddc::DDC0_PER_SLOT). The net loop calls it right
    /// after each tick, between two checks of 1027 and 1029 (net.rs read_hp; 0054, 0141), so no
    /// other send shares its stretch. The last packet's SPI DMA ends inside the slot's time
    /// (`chip.complete()`), not in the 1027 check after it, whose first access would wait for it
    /// anyway (Ch394::udp_send_deferred; emu's prove run on 3e99a61f: about 0.8 ms per packet
    /// showed as untimed "other" in the long-pass lines); packing still overlaps the DMA within a
    /// slot of several packets.
    pub fn ddc0_slot(&mut self, chip: &mut Chip) {
        crate::wakes::count(crate::wakes::Net::Slots, 1);
        let t = crate::now();
        let packets = self.ddc0_slot_packets(t.as_millis());
        // One packet at a time, the safety tick between (gate on the net-task sections, 30 Dec):
        // beside a DUC stream the slot's four packets, 3.2 ms of SPI and over 6.4 ms under the
        // DRDY load, were one stretch with no limit check. Each packet's data ends before the
        // tick (complete), so the tick's own sends find the bus free. Against 1027's 10 ms bound
        // beside a DUC stream (spec 4358a9a0; the only case of four packets), gate 600 N1: four
        // packets, 4 x 794 us of SPI, and up to three ticks between (step_tick_key_us and
        // step_tick_limits_us each, measured on emu), about 3.2 ms plus the ticks unloaded and
        // twice that under a 51 % DRDY load: under 10 ms while each tick stays under about 0.6
        // ms loaded; GET_STATS hp_gap_beside_us on this tree measures it (emu, before a keying
        // build; read on virtual time or with the wake lag allowed, gate 605 N1, mgmt::Stats).
        for i in 0..packets {
            if i != 0 {
                self.slot_tick(chip);
            }
            self.ddc0_pass(chip, 1);
            let _ = chip.complete();
        }
        let us = crate::since(t).as_micros();
        self.max_slot_us = self.max_slot_us.max(us);
        crate::net::pass_part(g7250_radio::mgmt::STEP_SLOT, us);
    }

    /// The safety tick between two packets of a slot, once due (net.rs check_ticked's tick without
    /// its reads of 1027: beside a DUC stream 1027's bound is 10 ms, spec 4358a9a0): the key
    /// path's tick, then the limits.
    fn slot_tick(&mut self, chip: &mut Chip) {
        if self.safety_tick_due(crate::now().as_micros()) {
            self.tick_key(chip, crate::now_ms());
            self.tick_limits(chip, crate::now_ms());
        }
    }

    /// The slot's cap: ddc::DDC0_PER_SLOT_BESIDE_DUC while DDC0 is first beside a DUC stream
    /// (unkeyed, a DUC stream running by 0143's rule, P2::duc_stream_running), where 1027's bound
    /// is 10 ms (B2.3 firmware note, B10.7 item 2; spec 4358a9a0); else ddc::DDC0_PER_SLOT, under
    /// the 2 ms bounds of 1027 and 1029 (no DUC stream; keyed beside one, 1029 first; keyed CW or
    /// tune carrier, whose I&Q feeds no DUC).
    fn ddc0_slot_packets(&mut self, now: u64) -> usize {
        let stream = self.duc_stream_running(now);
        if self.ddc0_first() && !self.transmitting() && stream { g7250_radio::ddc::DDC0_PER_SLOT_BESIDE_DUC } else { g7250_radio::ddc::DDC0_PER_SLOT }
    }

    /// DDC0 has the bus first (B10.7 "DDC0 beside a DUC stream" item 2; 0142): DDC0 runs (its
    /// `STREAM_STATUS` byte running, so offered and not in the keyed pause) and the radio is not
    /// keyed beside a DUC stream (unkeyed, or keyed in CW or with the tune carrier, which discard
    /// the host's I&Q; spec ad70470b). Then the net loop reads port 1029 as the budget allows
    /// (net.rs read_hp_drained); keyed beside a DUC stream, 1029 comes first.
    pub fn ddc0_first(&self) -> bool {
        self.regs.stream_status as u8 == g7250_radio::stream::RUNNING && !self.keyed_beside_duc()
    }

    /// Whether the owner's DUC I&Q feeds the DUC now (B10.7 "DDC0 beside a DUC stream" item 3):
    /// the FIFO takes it (a session, record `tx` bits 1 and 4, no update, no refusal;
    /// P2::duc_takes_iq) and the radio is not keyed with its own CW or the tune carrier.
    fn duc_feeds(&self) -> bool {
        self.duc_takes_iq() && !(self.transmitting() && !self.key.duc_iq_in_use_from_the_sequence())
    }

    /// Whether a DUC stream runs now (B2.3 "Beside a DUC stream" items 1 and 2; 0143): ended at
    /// once on an owner change or when the owner's I&Q stops feeding the DUC, else 25 ms after its
    /// last packet (ddc::DUC_STREAM_END_MS).
    // Out of line: four callers each held a copy (the flash budget; paired with 0152 (a) T6).
    #[inline(never)]
    pub fn duc_stream_running(&mut self, now: u64) -> bool {
        let (owner, feeds) = (self.session.owner(), self.duc_feeds());
        self.duc_stream.running(owner, feeds, now)
    }

    /// A check that leaves port 1029 unread (DDC0 first with a DDC0 packet waiting; net.rs
    /// read_hp_drained): while a DUC stream runs, a datagram held in the socket is an arrival
    /// (0143 item 1, the socket's received size), so the stream does not end while its packets
    /// wait unread. One register read of 1029, and only while a stream runs.
    pub fn duc_check_held(&mut self, chip: &mut Chip, now: u64) {
        if self.duc_stream_running(now) && chip.rx_pending(1 << S1029).is_ok_and(|m| m != 0) {
            let (owner, feeds) = (self.session.owner(), self.duc_feeds());
            self.duc_stream.held(owner, feeds, now);
        }
    }

    /// A keyed DDC0 slot ahead of port 1029 (B10.7 "DDC0 beside a DUC stream" item 1; 0145 (c);
    /// T-B10-58): keyed beside a DUC stream, DDC0 running (at or below `ddc0_keyed_max`, so not in
    /// the keyed pause), a DDC0 packet's worth waiting, and the DUC FIFO holding at least
    /// ddc::KEYED_SLOT_DUC_MARGIN_MS of samples. net.rs read_hp_drained then sends one packet right
    /// after a 1029 read and its 1027 check. Otherwise 1029 comes first and DDC0 waits; a sample
    /// it loses meanwhile is an unintended loss (byte 30 bit [0], rx_lost), not reason 15.
    pub fn keyed_slot_ok(&self) -> bool {
        self.keyed_beside_duc()
            && self.regs.stream_status as u8 == g7250_radio::stream::RUNNING
            && self.ddc0_backlog()
            && g7250_radio::ddc::keyed_slot_allowed(duc(|f| f.len_samples()))
    }

    /// Keyed beside a DUC I&Q stream (B10.7 "DDC0 beside a DUC stream"; 0142, spec ad70470b): from
    /// the first step of the key sequence to the unkey (transmitting), while the owner's DUC I&Q
    /// feeds the DUC (keypath duc_iq_in_use: SSB, AM, FM from port 1029; not keyed CW or the tune
    /// carrier, which discard the host's I&Q).
    /// Reason 17's state at this tick (0148 (c); ddc::MarginWait): waiting while keyed beside a
    /// running DUC stream with DDC0 running or already in this pause; the margin as 0145 (c)'s
    /// slot judges it. Its exit is the FIFO at the margin, the unkey, or the DUC stream's end.
    fn margin_wait_tick(&mut self, now: u64) {
        let status = self.regs.stream_status as u8;
        let ddc0 = status == g7250_radio::stream::RUNNING || status == g7250_radio::stream::DUC_MARGIN_WAIT;
        let waiting = ddc0 && self.keyed_beside_duc() && self.duc_stream_running(now);
        let margin_ok = g7250_radio::ddc::keyed_slot_allowed(duc(|f| f.len_samples()));
        let ksps = self.session.ddc.map_or(0, |d| d.rate_ksps);
        self.margin_wait.update(crate::now().as_micros(), waiting, margin_ok, ksps);
    }

    /// Keyed beside a DUC stream, from the key sequence's first step (A3.9a item 4; spec
    /// db509927): the relay settle and the key wait of a PTT key count, so DDC0's reason-15 pause
    /// and 1029's lead start there.
    pub fn keyed_beside_duc(&self) -> bool {
        self.transmitting() && self.key.duc_iq_in_use_from_the_sequence()
    }

    /// The High Priority status packet (B9.4) if it is due: from the tick, and while keyed also
    /// between the entries of the net pass (status_keyed), so that the 1 ms holds when a pass
    /// reads the host's DUC I&Q and lasts longer than 1 ms (T-B9-01; emu on 1aa884f7).
    fn status_pass(&mut self, chip: &mut Chip) {
        if let Some(owner) = self.session.owner() {
            // B9.4: every 50 ms, every 1 ms while transmitting (2 ms beside a DUC stream), at once when byte 4 or 5
            // changes (at most one per 1 ms). Bytes 4 and 5 are 0 in this build (no PTT/KEY input
            // in v1.0, 0030; FPGA bus closed), so only the periods act. The clock runs in µs: the
            // net task wakes at its next due time while keyed (status_due_us), so the 1 ms holds.
            let now_us = crate::now().as_micros();
            // 0152 (b1) (B9.4, spec 81711261): every 2 ms while keyed beside a DUC stream (the
            // owner's DUC I&Q feeding the DUC, the stream running, B2.3 items 1 and 2); keyed with
            // the radio's own CW or the tune carrier, or with no DUC stream, 1 ms.
            let beside = self.keyed_beside_duc() && self.duc_stream_running(now_us / 1000);
            self.status_clock.set_beside_duc(beside);
            if self.status_clock.due_us(now_us, self.transmitting(), [0, 0]) {
                // Table B9-1, built and tested in g7250_radio::telemetry::status_packet: byte 30
                // bit [2] DUC underflow (B10.7) and bit [0] DDC0 data lost since the last status
                // packet (B11.7); bytes 31-32 and 35-36 the DDC0 ring and DUC FIFO depths in
                // samples; bytes 14-15, 22-23, 49-50 the raw ADC1 words (B9.3; PLAN 22).
                let (duc_underflow, duc_samples) = duc(|f| (f.underflow_since().is_some(), f.len_samples()));
                // The DDC0 ring is only filled with a bus permit; without one it reads 0 and is
                // not linked in (6 KiB of RAM the stack keeps; board/check-stack.py).
                let ddc_samples = if g7250_safety::fpga_gate::permit().is_some() { crate::rx::RING.len() / g7250_radio::ddc::SAMPLE_BYTES } else { 0 };
                let b = g7250_radio::telemetry::status_packet(&g7250_radio::telemetry::StatusInputs {
                    seq: self.seq_status,
                    ddc_lost: self.ddc0.take_overrun(),
                    duc_underflow,
                    ddc_samples: ddc_samples as u32,
                    duc_samples: duc_samples.min(u32::MAX as u64) as u32,
                    // The published words as they stand (S5): the tick's fresh() keeps them current.
                    raw: crate::telemetry::published(),
                });
                self.seq_status = self.seq_status.wrapping_add(1);
                let _ = chip.udp_send(S1025, owner.0, owner.1, &b);
            }
        }
    }

    /// While keyed with an owner, the status packet if due: the net task calls this between the
    /// entries of session::P2_PASS (B9.4; T-B9-01: two DUC I&Q datagrams, about 1.5 ms over SPI,
    /// in one pass).
    /// The status packet when due while not transmitting, from every check of 1027 (B9.4; T-B9-01:
    /// every unkeyed gap at most 55 ms). The pass's tick alone held it 71 to 77 ms in an 82 ms
    /// DDC0 catch-up pass after an unkey (emu's proving job on e69e873d). Keyed, status_keyed
    /// sends it before every 1029 read and pass entry, as before. The clock counts each period
    /// from the last due time, so a gap is at most 50 ms plus the longest stretch between checks
    /// (one 4-packet DDC0 slot, about 4 ms; radio tests/read_bounds.rs).
    pub fn status_check(&mut self, chip: &mut Chip) {
        if !self.transmitting() && self.status_due_us().is_some() {
            self.status_pass(chip);
        }
    }

    pub fn status_keyed(&mut self, chip: &mut Chip) {
        if self.transmitting() && self.status_due_us().is_some() {
            let t = crate::now();
            self.status_pass(chip);
            let us = crate::since(t).as_micros();
            self.max_status_keyed_us = self.max_status_keyed_us.max(us);
            crate::net::pass_part(g7250_radio::mgmt::STEP_STATUS_KEYED, us);
            crate::wakes::count(crate::wakes::Net::StatusKeyedUs, us);
        }
    }

    /// DDC0 on this pass (B6), only with the FPGA bus permit and P-RX-2 (B6.1; 0060); neither
    /// exists in this build, so nothing here runs. The 0x01 frame for the set-up in force (the
    /// DDC-specific rate, the High Priority phase word) is written when the engine asks for it,
    /// which is only with the RF section in the safe state of A3.6: not armed, not keyed (B6.1;
    /// [HIS] HIS 80, HIS 85). The DRDY reader (rx.rs) is off while the frame changes, and the
    /// samples of the old frame are dropped. While streaming, the samples the reader put in the
    /// ring go out in packets to the owner from port 1035 (B6.1); a packet the CH394 does not
    /// take, or samples the full ring dropped, set High Priority status byte 30 bit [0] (B11.7).
    /// A DDC0 packet's worth waits for the next slot (ddc::Ddc0::backlog): the net loop then
    /// makes its next pass at once instead of sleeping.
    pub fn ddc0_backlog(&self) -> bool {
        self.rx_cal.is_some() && self.ddc0.backlog(&crate::rx::RING)
    }

    /// The RF section in the safe state of A3.6 for a DDC0 frame write: not armed, not keyed
    /// (B6.1; [HIS] HIS 80, HIS 85). Else a new set-up waits (Ddc0::step; reason 16, 0144).
    fn rf_safe(&self) -> bool {
        self.tx.state() != g7250_safety::tx::ArmState::Armed && self.tx.keyed().is_none() && self.key.keyed().is_none()
    }

    /// `max_packets`: the slot's cap, or 0 for the keyed pause's drain from the tick (no packet
    /// is sent while paused, so it reads nothing over the network bus).
    fn ddc0_pass(&mut self, chip: &mut Chip, max_packets: usize) {
        let Some(permit) = g7250_safety::fpga_gate::permit() else { return };
        let Some(cal) = self.rx_cal else { return };
        let status = self.stream_status() as u8;
        let want = g7250_radio::ddc::want(status, self.session.ddc, self.session.ddc0_word);
        // Reason 15: the keyed pause beside a DUC stream (0142; ddc::Ddc0::set_keyed_pause).
        self.ddc0.set_keyed_pause(g7250_radio::ddc::keyed_pause(status), crate::now().as_micros());
        let rf_safe = self.rf_safe();
        let owner = self.session.owner();
        let mut board = crate::rx::Board { permit: &permit, cal: &cal };
        // Packets accepted as sent whose data then failed to reach the chip, or whose SEND
        // ended by TIMEOUT: lost, with their numbers (B11.7; Ddc0::failed_sends).
        self.ddc0.failed_sends(chip.accepted_lost(S1035), chip.sends[S1035 as usize]);
        // The loss result stays in Ddc0 for the next status packet (Ddc0::take_overrun).
        // SAFETY: the tick is the ring's only consumer.
        let _ = unsafe {
            // One packet at most (ddc::DDC0_PER_SLOT): the net loop reads 1029 and 1027 right
            // after the tick (0141, 0054); what waits goes at the next slot.
            self.ddc0.pass_max(&mut board, &crate::rx::RING, &cal, want, rf_safe, max_packets, |p| {
                // The packet's data goes to the chip by DMA while the next one is packed; its
                // SEND follows at the next access to the chip (Ch394::udp_send_deferred).
                // Err(SendTimeout) reports an earlier packet's TIMEOUT, counted through
                // accepted_lost above whoever read it; this packet went (fw-m2's T1 on a9384502).
                let sent = owner.is_some_and(|o| matches!(chip.udp_send_deferred(S1035, o.0, o.1, p), Ok(()) | Err(g7250_ch394::Error::SendTimeout)));
                if sent {
                    crate::wakes::count(crate::wakes::Net::Ddc0Sent, 1);
                }
                sent
            })
        };
        // Reason 16 ends at the pass that writes the frame (0144 item 3): running pushed from
        // that pass, not a tick later (Ddc0::waits_for_safe_state).
        if status == g7250_radio::stream::SETUP_WAITS {
            self.update_stream_status(chip);
        }
    }

    /// Unkey and drop the arm with `MAINTENANCE` (Table A3-1 event 11) before flash work or a
    /// commanded reset (A1.6, A1.9; B2.3 "Flash work", 0055); the new arm state and token are
    /// pushed to the owner. Nothing changes while not armed (A3.2).
    /// The fault latch (A3.5) into the registers: on a change, an entry unkeys and drops the arm
    /// (`FAULT`), and `SAFETY_STATE`, `FAULT_CODE`, `FAULT_FLAGS` and `FAULT_CLASS` are pushed to
    /// the owner (B8; on change). Called every pass.
    pub fn sync_faults(&mut self, chip: &mut Chip, now: u64) {
        // 0088 (a): the arm opens nothing; the TX path check pauses only while keyed (A3.4d, the
        // CW hang delay included).
        crate::fault::TX_OPEN.store(self.key.tx_path_open(), core::sync::atomic::Ordering::Relaxed);
        let f = crate::fault::now();
        if f == self.regs.faults {
            // A failed key's mark ends at this check when no fault entry took it (T-A3-79).
            self.key.faults_synced();
            return;
        }
        self.regs.faults = f;
        if f.active() {
            let mut rf = crate::BoardRf;
            if self.tx.drop(DropReason::Fault, &mut rf) {
                self.key.arm_dropped();
                self.regs.armed = false;
                self.event(&[(regmap::addr::TX_ARM_STATE, self.tx.arm_state_reg()), (regmap::addr::TX_ARM_TOKEN, self.tx.token())]);
                self.sync_tx_state(chip, now);
            }
        }
        {
            use regmap::addr::{FAULT_CLASS, FAULT_CODE, FAULT_FLAGS, SAFETY_STATE};
            self.event(&[(SAFETY_STATE, f.safety_state()), (FAULT_CODE, f.first_code()), (FAULT_FLAGS, f.flags()), (FAULT_CLASS, f.class())]);
        }
        self.flush_events(chip, now);
        // The fault entry's drop took a failed key's mark, if any (KeyPath::arm_dropped); else it
        // ends here (T-A3-79).
        self.key.faults_synced();
    }

    pub fn disarm_for_maintenance(&mut self, chip: &mut Chip, now: u64) {
        self.disarm_with(DropReason::Maintenance, chip, now);
    }

    /// Unkey and drop the arm with `reason` before a management request's flash work (B2.3).
    /// The `TX_ARM_STATE` and `TX_STATE` pushes go at once, or, within 1 ms of the last event
    /// packet (B9.4), from [`P2::flush_before_reply`] before the reply (T-A1-38): a commanded
    /// reset follows the reply with no P2 step in between, which would lose them.
    pub fn disarm_with(&mut self, reason: DropReason, chip: &mut Chip, now: u64) {
        let mut rf = crate::BoardRf;
        if self.tx.drop(reason, &mut rf) {
            self.key.arm_dropped();
            self.regs.armed = false;
            self.event(&[(regmap::addr::TX_ARM_STATE, self.tx.arm_state_reg()), (regmap::addr::TX_ARM_TOKEN, self.tx.token())]);
            self.sync_tx_state(chip, now);
            self.flush_events(chip, now);
        }
    }

    /// Event pushes still waiting for B9.4's 1 ms spacing, to an owner that is there: the caller
    /// waits 1 ms and calls [`P2::flush_before_reply`] (T-A1-38).
    pub fn events_waiting(&self) -> bool {
        self.event_batch.waiting() && self.session.register_destination().is_some()
    }

    /// The waiting event pushes, before a management reply (T-A1-38; B9.4 spacing kept).
    pub fn flush_before_reply(&mut self, chip: &mut Chip, now: u64) {
        self.flush_events(chip, now);
    }

    /// A DUC I&Q packet on port 1029 (B10.7). It enters the FIFO only from the owner during its
    /// session, with record `tx` bits 1 and 4 set and no DUC-specific refusal standing; anything
    /// else is discarded whole and counted, with no other effect. `whole` false: the net loop read
    /// only the header and the sequence number (while TX is not armed, [`P2::duc_header_only`]):
    /// the owner check, the gap counter and the counts as for a whole packet, and the samples
    /// discarded, never the FIFO (B10.7 "DDC0 beside a DUC stream" item 3; 0142).
    pub fn duc_iq(&mut self, chip: &mut Chip, from: Addr, p: &[u8], whole: bool, now: u64) {
        if self.duc_iq_cpu(from, p, whole, now) {
            self.old_owner_packet(chip, from, now);
        }
    }

    /// [`P2::duc_iq`] without the chip: everything but the old-owner notice, which the caller
    /// sends when this returns true (net.rs runs this while the next datagram's data comes in
    /// over SPI6, with the chip held by the read: fw-m4's item 3, gate review 172). The notice's
    /// state (session::Notices) is apart from what this changes, so sending it after is the same.
    pub fn duc_iq_cpu(&mut self, from: Addr, p: &[u8], whole: bool, now: u64) -> bool {
        // B11.15: discarded before the old-owner notice and the gap counter.
        if !self.subnet.admit(g7250_radio::session::SUBNET_1029, from) {
            return false;
        }
        // B11.3: a packet shorter than Table B11-1 is discarded whole with no effect: no
        // old-owner notice, no gap counter, not the FIFO; counted as a discard on 1029.
        if p.len() < g7250_radio::duc_fifo::PACKET_LEN {
            self.duc_iq_ignored += 1;
            return false;
        }
        let old_owner = self.session.owner() != Some(from);
        if !old_owner && let [a, b, c, d, ..] = *p {
            self.gaps_1029.on(u32::from_be_bytes([a, b, c, d]));
            // 0143 item 1: an arrival of the owner's packet, whole or its header alone; one that
            // does not feed the DUC ends the stream (item 2).
            let feeds = self.duc_feeds();
            self.duc_stream.read(from, Some(from), feeds, now);
        }
        // B10.7; 0124 (a): in a measurement build the flag counts as tx bit 4 for the owner's I&Q.
        let tx_ok = g7250_radio::duc_fifo::iq_tx_ok(self.tx.record_tx_bit1(), self.tx.record_tx_bit4(), self.measurement_flag());
        let ok = self.session.owner() == Some(from) && self.duc_takes_iq();
        if !ok {
            self.duc_iq_ignored += 1;
            if self.session.owner() != Some(from) {
                self.duc_foreign += 1;
            } else if !tx_ok {
                self.duc_not_tx += 1;
            }
            return old_owner;
        }
        // 0142 item 3: not armed, the samples were not read; no key comes before an arm (B10.2),
        // and from the arm on they are read in full.
        if !whole {
            return old_owner;
        }
        // A full FIFO while keyed, or I&Q while the keyer forms the RF: counted in the FIFO.
        // The packet's power for the crest factor (A3.4c) before the FIFO's lock, so its
        // per-sample work runs with interrupts enabled (DRDY, B11.7).
        let power = g7250_radio::fwd_window::packet_power(p.get(4..g7250_radio::duc_fifo::PACKET_LEN).unwrap_or(&[]));
        // The push's time under the DUC lock, interrupts on (M2'), on the load line
        // (duc_lock_us_ps, duc_lock_max_us; kept for one run, openg7250).
        let _ = duc(|f| {
            let t0 = g7250_board::flash::cycles_now();
            let r = f.push_with(p, now, power);
            crate::wakes::duc_lock(g7250_board::flash::cycles_now().wrapping_sub(t0));
            r
        });
        old_owner
    }

    /// Whether the FIFO may take a DUC I&Q packet from the owner now (B10.7: a session, record
    /// `tx` bits 1 and 4, no update, no DUC-specific refusal standing). False: [`P2::duc_iq`]
    /// discards every packet, whatever its source.
    fn duc_takes_iq(&self) -> bool {
        let tx_ok = g7250_radio::duc_fifo::iq_tx_ok(self.tx.record_tx_bit1(), self.tx.record_tx_bit4(), self.measurement_flag());
        self.session.owner().is_some() && !self.update_in_progress && tx_ok && !self.key.duc().refused()
    }

    /// Whether a DUC I&Q packet is read only as far as the CH394's header and its sequence number
    /// (net.rs duc_want): while TX is not armed (not armed, not keyed), B10.7 "DDC0 beside a DUC
    /// stream" item 3 (0142): no key comes before an arm (B10.2), and from the arm on the samples
    /// are read in full, so the FIFO holds at a key only samples received since the arm. About
    /// 70 µs a packet instead of 790 (emu's 0142 runs: an unkeyed DUC stream at 192 kS/s read
    /// whole took 65 % of the SPI).
    pub fn duc_header_only(&self) -> bool {
        self.tx.state() != g7250_safety::tx::ArmState::Armed && self.tx.keyed().is_none() && self.key.keyed().is_none()
    }

    /// DDC0 packets skipped by B11.7's loss rule since power-on (Table M-6 rx_lost, 0130).
    pub fn rx_lost(&self) -> u64 {
        self.ddc0.rx_lost()
    }

    /// DUC I&Q packets dropped while keyed in CW, and samples dropped from the FIFO by depth or
    /// age (Table M-6 duc_cw_drop, duc_fifo_drop).
    pub fn duc_drops(&self) -> (u64, u64) {
        duc(|f| (f.dropped_cw, f.dropped_old + f.dropped_full))
    }

    /// The radio's address changes (Set IP, B3.9; A1.6 C-1): a running session ends, the arm
    /// drops with SESSION_CHANGED (Table A3-1 event 9), nothing is carried over (B5.4 item 3).
    pub fn address_changed(&mut self, _chip: &mut Chip, _now: u64) {
        // The session ends; its counters keep their value (B2.7; 0022 §86 item 10) and go on if
        // the same host starts the next session.
        if let Some(owner) = self.session.address_changed() {
            let mut rf = crate::BoardRf;
            // B3.9-f: SESSION_CHANGED (regmap::end_session, host-tested).
            regmap::end_session(&mut self.regs, &mut self.tx, &mut self.key, EndDrop::Reason(DropReason::SessionChanged), &mut rf);
            self.was_keyed = false;
            duc(|f| f.unkey());
            println!("p2: session of {}:{} ended (address change)", crate::net::ip_str(owner.0).as_str(), owner.1);
        }
    }

    /// While a wait for RF gone runs (net.rs rf_gone_wait): an address change (address_change;
    /// A1.11a), whose session is over, and a SET_CONFIG that dropped the arm before its store
    /// write (B2.3 "Flash work"), whose session goes on (a C-3 change). The key path's pass alone,
    /// which drives the unkey sequence to RF gone (its poll, the relays, the sensor readings it
    /// judges RF by). Nothing is sent and no P2 port is read: the next tick catches up.
    ///
    /// The backstop's stamps as in the normal pass (A3.6 "Stall while keyed", 0147 (b); KH1):
    /// stamp_key after the key path's tick, stamp_tick after the limits step, every ms. Without
    /// them the backstop kept the last stamp before the disarm (keyed, the tick frozen) and tripped
    /// "keyed-stall" 19 ms into the wait, which lasts t_rf_off or longer (emu, dedd9601 count:
    /// T-A1-30's C-3 SET_CONFIG while armed, T-A1-35's address changes). The wait itself is still
    /// watched: if it stops stepping, the stamps stop too and the backstop trips as designed.
    pub fn rf_off_pass(&mut self, now: u64) {
        let mut rf = crate::BoardRf;
        let _ = self.key.tick(now, self.regs.keyed_timeout_ms, self.regs.tx_time_in_force(), &mut self.tx, &mut rf);
        crate::backstop::stamp_key(self.key.last_hp_ms(), self.key.keyed_or_keying(), self.regs.keyed_timeout_ms);
        self.note_live();
        let kctx = self.key_ctx(&[]);
        let _ = self.key.poll_relays(now, &mut self.tx, &kctx, &mut rf);
        let iq_silent = duc(|f| f.silent_since(now.saturating_sub(1)));
        let _ = crate::telemetry::limits_step(&mut self.key, &mut self.tx, now, iq_silent, &mut rf);
        crate::backstop::stamp_tick();
    }

    /// Discovery byte 4 (B3.4) and the REDISCOVERY drop (Table A3-1 event 12).
    pub fn discovery_from(&mut self, from: Addr) -> bool {
        // B3.2-h (Session::rediscovery, host-tested): the owner's IP and port drop the arm.
        if self.session.rediscovery(from) {
            let mut rf = crate::BoardRf;
            let _ = self.tx.drop(DropReason::Rediscovery, &mut rf);
            self.key.arm_dropped();
        }
        self.session.discovery_in_use(from)
    }
}
