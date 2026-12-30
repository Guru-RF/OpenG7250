//! The core of the reference model: a deterministic state machine of the G7250 main unit as
//! seen on the network (spec parts A and B). No I/O: `on_datagram` and `tick` take the time in
//! microseconds and return the datagrams to send. The UDP shell is `main.rs`.
//!
//! Modelled in T1: B2 ports, B3 discovery and Set IP, B4 record, B5 session / takeover /
//! watchdog / set-up phase / restart, B6 DDC0 stream and refusals, B7 field handling, B8 register
//! map with every write rejection, B9 status packet, B10 arm handshake (locked and unlocked) with
//! a minimal keying model (PTT edge, keyed timeout, PA enable, TX ranges, mode class), the CWX
//! keyer of B10.5a with its timing (keyer.rs; 0046) and the key.log fixture, B11 minimum
//! lengths and B11.6a numbering, A1 management channel (mgmt.rs), the ATU tune cycle (atu.sim),
//! sensors, the sensor limits of Table A3-2 and the fault state of A3.5 (safety.rs; sensor.set), the
//! forward-power bounds of A3.4c and Table A3-3 with a simulated linear PA (pa.rs; pa.detector, pa.observe).
//! The RF path of A3.1b, A3.9, A3.9a for PTT and the ATU tune cycle (rfpath.rs; rf.log): relay states, the
//! key and unkey sequences, RF gone, the bounded wait; the CWX keyer with break-in: its first element held
//! until RF (B10.5a item 4), the hang delay (A3.4d; TX_STATE bit 0 for the whole transmission).
//! Not modelled: break-in clear (CWX or KEY inside the owner's PTT transmission, B10.5b item 2), the hardware
//! keyer from KEY, the TX IQ underrun unkey (B10.5, reason 3; the DUC FIFO itself is in duc.rs), wideband, level 2,
//! firmware update transfer; the parts of the safety limits
//! that safety.rs names in its header (stuck and out-of-range sensors, the temperature filter; proposed
//! 0091 (a) and 0107 (a) item 2 only with --proposed).
//!
//! PLACEHOLDERS: with TX unlocked the model runs on simulated values of Annex P (Annex P "Tests"):
//! the calibration set, the thresholds, hysteresis and times of safety.rs, the built-in limits of
//! Config, and every time named "simulated". None is measured and none comes from the HIS. A pass on
//! the model is no radio result until Annex P is measured on the radio.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};

use crate::cap;
use crate::codes::*;
use crate::keyer::{self, Keyer};
use crate::mgmt::Mgmt;
use crate::util::*;

pub const MS: u64 = 1_000;
/// The firmware in the slots (A1.8): survives resets; the boot stage picks the running slot.
#[derive(Debug, Clone)]
pub struct Image {
    pub version: (u8, u8, u16),
    pub len: u32,
    pub sha: [u8; 32],
    /// confirmed (A1.8 self-confirmation) or the factory image
    pub good: bool,
    /// IDENTIFY tag 9 (0067): 1 good, 2 bad (the image check failed when last judged); an
    /// erased slot or one whose staging has not ended with a good verify is None (0)
    pub integ: u8,
    /// a word of the slot changed after it was judged (model fixture slot.corrupt): the next
    /// judgement fails
    pub corrupt: bool,
}

/// The reference model's image record (model only; 0067 leaves the layout to the firmware), at
/// offset 0 of an image, 28 bytes, big-endian: "G7RM", hardware u16, kind u8 (1 application,
/// 2 boot stage), slot u8, version (u8, u8, u16), recorded length u32, initial stack pointer u32,
/// entry point u32, CRC-32 u32 over the recorded length with these 4 bytes taken as 0. Model
/// addresses: slot n at 0x0800_0000 + first sector x 128 KiB (Table LAYOUT), RAM at
/// 0x2000_0000-0x2001_FFFF and 0x2400_0000-0x2407_FFFF.
pub struct Record {
    pub version: (u8, u8, u16),
    pub len: u32,
    pub slot: u8,
}

/// The image check of 0067 item 1 on the model's record; Err names the check that failed.
pub fn image_check(d: &[u8], slot: u8) -> Result<Record, &'static str> {
    let be32 = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    if d.len() < 28 || &d[0..4] != b"G7RM" {
        return Err("no-record");
    }
    if u16::from_be_bytes([d[4], d[5]]) != 0x00C8 {
        return Err("hardware");
    }
    if d[6] != 1 {
        return Err("kind");
    }
    let len = be32(12);
    if len > Firmware::slot_size(slot) || len as usize > d.len() || len < 28 {
        return Err("length");
    }
    if d[7] != slot {
        return Err("slot");
    }
    let mut c = d[..len as usize].to_vec();
    c[24..28].copy_from_slice(&[0; 4]);
    if crate::crypto::crc32(&c) != be32(24) {
        return Err("integrity");
    }
    let sp = be32(16);
    if !((0x2000_0000..=0x2002_0000).contains(&sp) || (0x2400_0000..=0x2408_0000).contains(&sp)) {
        return Err("vectors");
    }
    let base = 0x0800_0000 + LAYOUT[(slot - 1) as usize].0 as u32 * SECTOR_BYTES;
    let e = be32(20) & !1;
    if !(base..base + Firmware::slot_size(slot)).contains(&e) {
        return Err("vectors");
    }
    Ok(Record { version: (d[8], d[9], u16::from_be_bytes([d[10], d[11]])), len, slot: d[7] })
}

#[derive(Debug, Clone)]
pub struct Firmware {
    /// 1 slot A, 2 slot B (IDENTIFY tag 23)
    pub running: u8,
    pub slots: [Option<Image>; 2],
    /// start of an unconfirmed trial boot
    pub trial: Option<u64>,
    pub rolled_back: bool,
    /// trial.sim (model only): the next trial image keeps its network down
    pub sim_net_down: bool,
    /// the running trial image keeps its network down: it never confirms itself (0044)
    pub trial_net_down: bool,
}

/// Flash layout of the model (IDENTIFY tag 25, 0062): in 128 KiB sectors, slot A, slot B, store.
pub const LAYOUT: [(u8, u8); 3] = [(2, 2), (4, 2), (6, 2)];
pub const SECTOR_BYTES: u32 = 128 * 1024;
/// The store's first sector (6; LAYOUT's third entry): the model's store writes are logged there.
pub const STORE_BASE: u32 = 0x0800_0000 + 6 * SECTOR_BYTES;

impl Firmware {
    pub fn slot_size(slot: u8) -> u32 {
        LAYOUT[(slot - 1) as usize].1 as u32 * SECTOR_BYTES
    }
    pub fn other(&self) -> u8 {
        3 - self.running
    }
    pub fn running_image(&self) -> Option<&Image> {
        self.slots[(self.running - 1) as usize].as_ref()
    }
    pub fn other_image(&self) -> Option<&Image> {
        self.slots[(self.other() - 1) as usize].as_ref()
    }
}

/// TX_STATE [11:8] source CWX, ATU (Table B8-2)
pub const SRC_CWX: u8 = 2;
pub const SRC_ATU: u8 = 4;

/// The ATU tune cycle of A3.9b. The model has no ATU: how a cycle ends is set by the atu.sim
/// fixture (model only), and so is the ATU tune time, which is pending hardware (P-ATU-1).
#[derive(Debug, Clone)]
pub struct Atu {
    /// ATU_STATE once P-ATU-1 is set (0 off or bypassed, 2 tuning, 3 tuned, 4 failed)
    pub state: u32,
    /// the running cycle: (start, end by itself at, ends tuned)
    pub cycle: Option<(u64, Option<u64>, bool)>,
    pub last_end: Option<u64>,
    /// atu.sim: the next cycle's result (Some(true) tuned, Some(false) failed, None never by
    /// itself) and after how long
    pub sim_result: Option<bool>,
    pub sim_after_us: u64,
    pub tune_time_us: u64,
    /// the next ATU relay step of the running cycle (rf.log "atu_relay"): (due at, step number)
    pub next_relay: Option<(u64, u32)>,
    /// the ATU memory (A3.9 "ATU memory recall", A3.9b item 7): a stored state per frequency slot (ATU_SLOT_HZ, a
    /// placeholder: whether and per which frequencies the ATU stores states is HIS-08); 0 is bypass
    pub memory: std::collections::BTreeMap<u32, u32>,
    pub current: u32,
    pub next_id: u32,
}

/// The ATU memory's frequency slot (simulated; HIS-08).
pub const ATU_SLOT_HZ: u32 = 100_000;

/// The ATU's relay steps during a tune cycle: one every 20 ms of tune carrier (simulated; HIS-08 gives no
/// algorithm), the first 20 ms after RF on, so that the tune power is in force before any relay moves (A3.9b item 3).
pub const ATU_STEP_US: u64 = 20_000;


/// 0101: the simulated P-RF-4 attenuator steps in dB (HIS-07 gives the real ones).
pub const FE_STEPS_DB: [u8; 3] = [0, 10, 20];

impl Default for Atu {
    fn default() -> Atu {
        // tune time: the manual's "initial tuning <= 10 s" plus a 1 s margin (P-ATU-1 pending)
        Atu { state: 0, cycle: None, last_end: None, sim_result: Some(true), sim_after_us: 300 * MS, tune_time_us: 11 * S,
              next_relay: None, memory: Default::default(), current: 0, next_id: 1 }
    }
}
pub const S: u64 = 1_000_000;
/// 0142: a DUC I&Q stream runs while the owner's last DUC packet is at most this old (the FIFO's 25 ms, B10.7)
pub const DUC_STREAM_US: u64 = 25 * MS;
/// 0145: keyed beside a DUC stream at a rate up to `ddc0_keyed_max`, a DDC0 slot only while the DUC FIFO holds this much
pub const DDC0_SLOT_FIFO_US: u64 = 5 * MS;

#[derive(Debug, Clone)]
pub struct Config {
    pub ip: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub mac: [u8; 6],
    pub fw: (u8, u8, u16),
    pub beta: bool,
    /// Start with a complete simulated calibration set (Annex P, A1.12): record `tx` bit 4 = 1.
    /// The default is the r1.0 state before calibration: `tx` bit 4 = 0, TX frozen (0035, 0036).
    pub calibrated: bool,
    /// Start with a set that holds P-RX-2 only (DDC0 offered, B6.1), when not `calibrated`.
    pub rx_params: bool,
    /// Offered DDC0 rates: 48, 96, 192 ksps until P-NET-1 shows 50 MHz SPI (Annex P).
    pub ddc_rates: u32,
    /// Persistent limits (C-3). Built-in values per Table B8-2. SWR S2 and PA T3 are pending
    /// hardware (P-PWR-2): SIMULATED values, used only while a calibration set holds them.
    pub builtin_tx_time_ms: u32,
    pub builtin_fwd_power_mw: u32,
    pub builtin_swr_s2: u32,
    pub builtin_pa_temp_t3_mc: u32,
    pub boot_counter: u32,
    /// The F1 gate of A1.8a item 3 (P-SYS-5): closed unless the model is started with --f1 open.
    pub f1_open: bool,
    /// Decisions 0084 to 0110 were accepted on 5 Dec 2026 (spec bc0335a): the model follows them, with no switch.
    /// 0105: whether this build is a measurement build (SET_MEASUREMENT_FLAG; an arm without a complete calibration
    /// set under the flag); a release build answers the flag with 16 (--build release|measurement, default release).
    pub measurement_build: bool,
    /// 0094 (b): S2 and T3 (P-PWR-2) are board values held by the build, not by the calibration set; build_pwr2:
    /// whether this build holds them (--build-pwr2 on|off, default on)
    pub build_pwr2: bool,
    /// The build's P-RF-3 (a board value, 0094 (b)): (mode, P_rf_off mW), mode 0 threshold, 1 guard time; None: a
    /// build without it. 0119 joins P-SEN-3's threshold to it (--build-prf3 mode0:<mW>|mode1|off, default mode1).
    pub build_prf3: Option<(u8, u32)>,
    /// 0122: whether this build holds P-ATU-1 (a board value; --build-patu1 on|off, default on). Without it the ATU
    /// stays bypassed with its latches unwritten (ATU_STATE 5) and TX stays locked (A1.12 item 3).
    pub build_patu1: bool,
    /// P-SEN-2's bytes in place of the simulated value (None: encodings::simulated("P-SEN-2")); for tests of a
    /// P-SEN-2 that lists a sensor the model does not read (282ebbfa).
    pub sen2: Option<Vec<u8>>,
    /// The TX IQ underrun unkey of B10.5 (reason 3): on by default since the bench feeds DUC I&Q wherever it keys
    /// PTT (step 3 of the coordinator's plan, 30 Nov 2026); --underrun off turns it off.
    pub underrun: bool,
    /// --relays settle (RfPath::settle_first) and --t-rf-off-ms (RfPath::t_rf_off_us; 0 the built-in 30 ms): the
    /// model variants of P-RF-2 and P-RF-3 for T-A3-54; named in the endpoint's `model` entry
    pub relays_settle: bool,
    pub t_rf_off_ms: u64,
    /// --ddc0-keyed-max N (0142, 0145): record `ddc0_keyed_max` (0xCF), the highest DDC0 rate that runs keyed beside
    /// a DUC stream; 0 (default) pauses DDC0 keyed at every rate. A model variant for the half of T-B10-55 at or below
    /// the field, named in the endpoint's `model` entry
    pub ddc0_keyed_max: u32,
    /// Noise on the forward and reverse power words, in raw counts (0 to n, a fixed pseudo-random sequence), for a
    /// rehearsal of P-SEN-3's noise measurement (--sensor-noise N; default 0: the tests compare raw words exactly)
    pub sensor_noise: u16,
    /// T-B10-04 (m4-evidence gap 12): the arm's confirmation N us after the arm write passed B10.2 item 3, so that a
    /// High Priority packet can cross it as P2 allows (no order between ports); 0 (the default): confirmed at once.
    /// --arm-confirm-delay-ms N.
    pub arm_confirm_delay_us: u64,
}

/// What the application area holds: this firmware, or after a streaming installation (A1.8a item 3)
/// a stock image, or nothing valid (power lost after the first erase). Only with --f1 open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Own,
    Stock,
    Nothing,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            ip: Ipv4Addr::new(127, 0, 0, 1),
            netmask: Ipv4Addr::new(255, 0, 0, 0),
            mac: [0x02, 0x00, 0x00, 0x00, 0x72, 0x50],
            fw: (0, 1, 1),
            beta: true,
            calibrated: false,
            rx_params: true,
            ddc_rates: 0x07,
            builtin_tx_time_ms: 300_000,
            builtin_fwd_power_mw: 100_000,
            builtin_swr_s2: 3_000,
            builtin_pa_temp_t3_mc: 70_000,
            boot_counter: 1,
            f1_open: false,
            measurement_build: false,
            build_pwr2: true,
            build_prf3: Some((1, 0)),
            build_patu1: true,
            sen2: None,
            underrun: true,
            relays_settle: false,
            t_rf_off_ms: 0,
            ddc0_keyed_max: 0,
            sensor_noise: 0,
            arm_confirm_delay_us: 0,
        }
    }
}

/// A received datagram. `to_ip` is the destination address when the shell knows it (for the
/// broadcast rules); `None` means the radio's own address.
#[derive(Debug, Clone)]
pub struct Rx<'a> {
    pub src: Host,
    pub local_port: u16,
    pub to_ip: Option<Ipv4Addr>,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tx {
    pub src_port: u16,
    pub dst: Host,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct General {
    pub raw: Vec<u8>,
}
impl General {
    fn b(&self, i: usize) -> u8 {
        self.raw[i]
    }
    pub fn wd_bit(&self) -> bool {
        self.b(38) & 1 != 0
    }
    pub fn pa_enable(&self) -> bool {
        self.b(58) & 1 != 0
    }
    pub fn reg_dest(&self) -> u16 {
        be16(&self.raw, 31)
    }
}

#[derive(Debug, Clone, Default)]
pub struct HpState {
    pub ptt: bool,
    pub ddc0_phase: u32,
    pub duc0_phase: u32,
    pub drive: u8,
    pub last_ptt1_at: Option<u64>,
    /// the CWX request (byte 5 bit [0] and a paddle bit) in the last packet
    pub cwx_req: bool,
    pub last_cwx1_at: Option<u64>,
    /// a 0->1 CWX edge failed the 10 ms test (B11.6a): the paddles count as released until
    /// the request is 0 again
    pub cwx_ignored: bool,
}

/// The order in which the UDP shell acts on the datagrams it read in one pass (one per socket): a High Priority
/// stop (run bit 0) first, then the set-up packets (General, DDC- and DUC-specific, registers, others), then a High
/// Priority packet with the run bit. [P2] orders nothing between ports (B2.4a); a host that ends a session and sets
/// up the next one at once (B5.1a) sends stop, set-up, run, and reading the set-up first would apply it to the old
/// session, which the stop then ends (ctl, 30 Nov: WATCHDOG_STATE 6 and no record at the start).
pub fn pass_rank(local_port: u16, data: &[u8]) -> u8 {
    if local_port == port::HIGH_PRIORITY && data.len() > 4 {
        if data[4] & 1 == 0 { 0 } else { 2 }
    } else {
        1
    }
}

/// RX-side and TX-side settings of a session (B5.1a, A3.6a).
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub general: Option<General>,
    /// A General packet with byte 38 bit [0] set was acted on in this session or its set-up.
    pub wd_general_seen: bool,
    /// A General packet was received in this session or its set-up. A General carried from an ended session
    /// (B5.4) is not one: WATCHDOG_STATE bit 2 "no General packet yet" (0039).
    pub general_seen: bool,
    pub ddc: Option<Vec<u8>>,
    pub duc: Option<Vec<u8>>,
    pub hp: HpState,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub owner: Host,
    pub last_cc: u64,
    pub s: Settings,
    pub next_status: u64,
    pub next_ddc: u64,
    pub record_sent: bool,
    pub port_not_honoured: bool,
    pub arm_confirmed_at: Option<u64>,
    pub keyed_at: Option<u64>,
    pub last_hp: u64,
    /// the newest sequence numbers received on ports 1027 and 1029 (B11.6)
    pub rx_seq: [Option<u32>; 2],
    /// High Priority numbering of B11.6a (unnumbered at every start, takeover and resynchronisation)
    pub hpn: HpNum,
}

/// B11.6a: the owner's High Priority numbering state.
#[derive(Debug, Clone, Copy, Default)]
pub struct HpNum {
    pub numbered: bool,
    /// consecutive packets with non-zero numbers each newer than the one before (unnumbered mode)
    pub streak: u8,
    pub last_num: Option<u32>,
    /// the last number accepted (numbered mode)
    pub last_acc: u32,
    /// packets in a row not newer than last_acc
    pub stale_row: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HpVerdict {
    Accept,
    Discard,
    Resync,
}

/// RFC 1982 with SERIAL_BITS = 32; 0 is never newer (B11.6a).
pub fn hp_newer(a: u32, b: u32) -> bool {
    a != 0 && a != b && a.wrapping_sub(b) < 1 << 31
}

impl HpNum {
    pub fn classify(&mut self, n: u32) -> HpVerdict {
        if !self.numbered {
            self.streak = match self.last_num {
                Some(p) if n != 0 && hp_newer(n, p) => self.streak.saturating_add(1),
                _ => (n != 0) as u8,
            };
            self.last_num = Some(n);
            if self.streak >= 3 {
                // numbered from the third of three; until then the unnumbered rule applies, also to it
                self.numbered = true;
                self.last_acc = n;
                self.stale_row = 0;
            }
            return HpVerdict::Accept;
        }
        if hp_newer(n, self.last_acc) {
            self.last_acc = n;
            self.last_num = Some(n);
            self.stale_row = 0;
            return HpVerdict::Accept;
        }
        self.stale_row = self.stale_row.saturating_add(1);
        let back = self.last_acc.wrapping_sub(n);
        let far = n != 0 && back > 1 << 16 && back < 1 << 31;
        if self.stale_row >= 5 || far {
            *self = HpNum { numbered: false, streak: (n != 0) as u8, last_num: Some(n), last_acc: 0, stale_row: 0 };
            return HpVerdict::Resync;
        }
        HpVerdict::Discard
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ArmState {
    pub state: u8,
    pub reject: u8,
    pub drop: u8,
    pub gen: u8,
}
impl ArmState {
    pub fn word(&self) -> u32 {
        (self.gen as u32) << 24 | (self.drop as u32) << 16 | (self.reject as u32) << 8 | self.state as u32
    }
}

#[derive(Debug, Clone, Default)]
pub struct TxState {
    pub keyed: bool,
    pub source: u8,
    pub unkey: u8,
    /// limit id with unkey reason 4 (TX_STATE [31:24])
    pub limit: u8,
    pub outside: bool,
}

/// Notional picture of the HIS 85 safe-state items, for the `hw.observe` fixture. The model
/// holds them in the safe state whenever it is not keyed; it never "keys" while TX is locked.
#[derive(Debug, Clone, Default)]
pub struct Hw {
    pub tx_levels: bool,
    pub chain_a_bit7_ever: bool,
    pub bias_nonzero_ever: bool,
    pub atu_latch_writes: u32,
    /// 0127: the strobe pulses of the ATU latches PD13, PG2, PG5 since boot, and the last value each holds (kept
    /// over a reset without power loss; no safe value is known, none is restored)
    pub atu_strobes: [u32; 3],
    pub atu_latches: [u8; 3],
}

pub struct Radio {
    pub cfg: Config,
    /// not Own: nothing of this firmware answers (A1.8a item 3)
    pub app: App,
    pub now: u64,
    pub booted_at: u64,
    pub record: Vec<u32>,
    pub session: Option<Session>,
    pub setup: Lru<Host, Settings>,
    pub last_owner: Option<Host>,
    /// RX-side settings carried for a restart by the same host (B5.4 item 1).
    pub carried: Option<Settings>,
    pub counters_continue: bool,
    pub seq: HashMap<u16, u32>,
    /// port 7250 counter for every answer to a host that is not the owner (0051); reset only
    /// by a reset of the radio
    pub nonowner_seq: u32,
    /// port 7250 counter of the old session towards the old owner, continued by the repeated
    /// TAKEOVER notice (0051)
    pub old_seq: u32,
    pub token: u32,
    pub token_n: u32,
    pub arm: ArmState,
    pub tx: TxState,
    pub mode_class: u8,
    pub keyed_timeout_ms: u32,
    pub session_limits: [u32; 4],
    pub persistent_limits: [u32; 4],
    pub write_rejects: u8,
    pub update_in_progress: bool,
    /// A1.9 (spec 976e69e1): a commanded reset accepted and waiting for RF gone (mgmt's pending reset); an arm request
    /// meanwhile gets MAINTENANCE (B10.2 item 3)
    pub reset_pending: bool,
    /// Table A3-2 forward power with a coupler reading injected while keyed (sensor.set fwd_power_mw, while_keyed):
    /// the time the REDUCE of the excursion started, the time the reading came back inside (a 100 ms window inside
    /// ends the run), and the REDUCE reported, held to the next TX request (spec 6c5f83f1; T-A3-02, T-A3-73)
    pub fwd_reduce_since: Option<u64>,
    pub fwd_inside_since: Option<u64>,
    pub fwd_reduce_held: bool,
    pub link_mbit: u16,
    pub stats: HashMap<String, u64>,
    /// the last log line per port and reason (B11.1: once per second), and per foreign DUC I&Q source (B10.7)
    drop_log: HashMap<(u16, &'static str), u64>,
    duc_foreign_log: HashMap<Host, u64>,
    /// 0142: the last DUC I&Q packet from the owner (a DUC stream runs while one came within DUC_STREAM_US), and
    /// DDC0's keyed pause, held from the key (or the first DUC packet while keyed) to the unkey
    last_owner_duc: Option<u64>,
    ddc0_paused: bool,
    /// 0144: DDC0's set-up in force (rate in ksps, DDC0 phase word), written only in the safe state (B6.1); a newer
    /// set-up asked for while armed or keyed is held (reason 16) until the disarm or an unkey into the safe state
    ddc0_applied: Option<(u16, u32)>,
    ddc0_held: bool,
    /// model fixture frame.fault (0146; T-A1-112): the next configuration frame gets byte 0 bit 2 set after the check
    /// at the write, so the firmware's check before the write finds it
    pub frame_fault: bool,
    /// 0148: DDC0's reason 17 pause (keyed beside a DUC stream at a rate up to ddc0_keyed_max, after one DDC0 packet
    /// period without a slot), and the due time of the first packet that waits for a slot (the wait's start)
    ddc0_short: bool,
    ddc0_wait_since: Option<u64>,
    /// the address and netmask in force, as the management channel sees them (A1.10, 0074); the
    /// sockets stay where the shell bound them
    pub addr: (Ipv4Addr, Ipv4Addr),
    pub log: Vec<(u32, u64, String)>,
    pub log_seq: u32,
    /// model fixture log.corrupt: this entry of the kept ring fails its check at the next start
    pub log_corrupt: Option<u32>,
    /// the commanded-reset word (A1.7; 0078): the sequence number of the reason line it names
    pub commanded: Option<u32>,
    /// IDENTIFY tag 17, the reset cause the boot stage named (0068)
    pub reset_cause: u8,
    /// model fixture flash.delay: the flash work of the next requests takes this long (ns or us as
    /// `now`), for this many requests (0069)
    pub flash_delay: (u64, u32),
    /// model fixture store.full: the next update request finds no room in the store (0067 addendum)
    pub store_full: bool,
    /// C-3 lost (A1.6 "Lost"; 0072): kept over every reset, the factory reset included; only a
    /// SET_CONFIG of every C-3 item ends it
    pub c3_lost: bool,
    /// model fixture c3.lose: the C-3 record cannot be read at the next start (0072)
    pub c3_unreadable: bool,
    /// 0121: a reset came while the management state was taken out (a reset from inside a request): the restore of
    /// the stored Set IP address is done when it is put back
    setip_reset_due: bool,
    /// 0117: the CH394's own MAC address (its registers; settable by the fixture ch394.mac, read at the next start);
    /// cfg.mac is the address in use, chosen from it at every start
    pub ch394_mac: [u8; 6],
    /// rx.signal counter (T-B11-17): the next DDC0 sample's index n at the 384 ksps base rate (the step per sample is
    /// the decimation, 384 / rate: 8, 4, 2, 1); each sample carries I = n mod 2^24 and Q = 2^24 - 1 - I, a test
    /// signal of known phase per sample whose step shows the rate (spec 4211d99; emu's shape). None: the normal content.
    pub rx_counter: Option<u32>,
    /// An arm accepted and its confirmation due at this time (cfg.arm_confirm_delay_us)
    pub arm_due: Option<u64>,
    /// 0125: RF_PATH_TEST's test state: (chain A frame, T/R state, time of the last RF_PATH_TEST)
    pub rf_test: Option<(u8, u8, u64)>,
    /// 0127: a 5-byte RF_PATH_TEST wrote the ATU latches since the last start: ATU_STATE reads 5 and every arm is
    /// rejected with NOT_CALIBRATED (also under the measurement flag) until the next start
    pub rf_latches_written: bool,
    /// 0127: the latch values of the running test state's last 5-byte command (for "a change" in the log, 311fc28)
    pub rf_test_latches: Option<[u8; 3]>,
    /// a start with C-3 lost has set the band limits to 0 W where the management state was out
    c3_zero_due: bool,
    /// model fixture reset.flags: the reset flags of the next start (0068 addendum)
    pub next_flags: Option<Vec<String>>,
    pub hw: Hw,
    pub scheduled: Vec<(u64, Tx)>,
    pub old_owner_notice: Option<(Host, u16, u64, u64, Vec<u8>)>, // host, dest port, until, last, packet
    /// A2.4: takeovers are logged at most once per second per pair of hosts, with a count: per pair (lower host
    /// first) the time of its last entry and the takeovers since, not logged
    pub takeover_log: HashMap<(Host, Host), (u64, u32)>,
    lim_disc: Limiter<Host>,
    lim_cap: Limiter<Host>,
    lim_notowner: Limiter<Host>,
    lim_link: Limiter<Host>,
    /// B5.8's total for the slow-link status answers: 10 per second (lim_link holds the 100 ms per source)
    lim_link_total: Limiter<u8>,
    lim_update: Limiter<Host>,
    last_unasked: HashMap<Host, u64>,
    /// None while a management request or tick runs (it holds the state itself); see reset()
    mgmt: Option<Mgmt>,
    pub resets: u64,
    /// The stored calibration set (A1.12); kept by FACTORY_RESET, lost only with the model.
    pub cal: Option<Calibration>,
    /// 0120: the stored entries this build does not accept (as SET_CALIBRATION would check them now, 0119 rules
    /// included), found at the start: they count as not held; the set itself stays as stored.
    pub cal_unheld: Vec<String>,
    /// The CWX keyer of B10.5a (0046).
    pub keyer: Keyer,
    /// The ATU tune cycle of A3.9b (0047).
    pub atu: Atu,
    /// The images in the two slots and the boot choice (A1.8).
    pub fw: Firmware,
    /// The key.log fixture (format v1.5): key changes and High Priority arrivals since start.
    pub keylog: Option<KeyLog>,
    /// The net.log fixture (format v1.6): the model's datagrams both ways since start.
    pub netlog: Option<NetLog>,
    /// net.drop (model, T-A1-93): (radio port, command code, replies left to drop) of the next replies dropped
    pub net_drop: Option<(u16, u16, u32)>,
    /// The flash.log fixture (format v1.8): the model's flash erases and programs since start (kept over resets).
    pub flashlog: Option<FlashLog>,
    /// sensors and the fault state (A3.4, A3.5; safety.rs, simulated values)
    pub sensors: crate::safety::Sensors,
    /// Table A3-2 sensor plausibility per P-SEN-2 sensor (0137), in SIM_CONV order: the last raw word read, the time
    /// it was first read unchanged (stuck), the time of the last word read (missing); None until the first read
    /// after a start
    pub plaus: [Option<(u16, u64, u64)>; 5],
    /// set by plausibility(): a P-SEN-2 sensor judged implausible at this read
    pub plaus_fault: bool,
    /// 282ebbfa: the first judged read, for the P-SEN-2 sensors the model does not read (missing from then on)
    pub plaus_unread_since: Option<u64>,
    pub faults: crate::safety::Faults,
    /// forward power, A3.4c and Table A3-3 (pa.rs, simulated)
    pub pa: crate::pa::Pa,
    /// the DUC FIFO of B10.7 (duc.rs)
    pub duc_fifo: crate::duc::DucFifo,
    /// the RF path of A3.1b, A3.9, A3.9a (rfpath.rs, simulated times)
    pub rf: crate::rfpath::RfPath,
    /// CW break-in: the first element held until RF (its On time), and the end of the hang delay (A3.4d)
    pub cw_hold: Option<u64>,
    /// B10.5b, break-in clear: a PTT transmission keyed with CW selected (DUC-specific byte 5 bit 1) forms no RF of its
    /// own; CWX elements form RF inside it, from when the RF path is ready (settle and RF delay); DUC I&Q is dropped.
    /// ptt_cw_block: a paddle bit raised before that and still held forms no RF until both bits are 0 (items 2.2, 2.3)
    pub ptt_cw: bool,
    pub ptt_cw_ready: bool,
    pub ptt_cw_block: bool,
    /// B9.4: the next periodic snapshot of the telemetry registers (every 1 s in a session) and the next push of the
    /// fast ones (every 10 ms while transmitting)
    pub tlm_next: Option<u64>,
    pub tlm_fast_next: Option<u64>,
    /// the time of the last pass of the main loop that read port 1027 (hp_gap_max_us)
    pub last_1027_read: Option<u64>,
    pub hang_until: Option<u64>,
    /// the unkey ends a CW transmission at an element's end or the hang delay's end: the keyer goes on
    pub keyer_ends: bool,
    /// the first element was a straight key held for `delta` until RF: its key-down ends `delta` after the
    /// release (B10.5a item 4: the element keeps its full length); the time of that end once released
    pub straight_delta: Option<u64>,
    pub cw_off_at: Option<u64>,
    /// the end of the last RF-commanded interval (t_blank of "RF while not keyed")
    pub last_unkey_at: Option<u64>,
    /// RF commanded (A3.9a item 6): the end of the last RF-commanded interval (an element's RF off, an unkey), and,
    /// inside a PTT transmission once DUC I&Q came, the time the last non-zero sample is fed to the DUC (its arrival
    /// plus the FIFO ahead of it)
    pub last_nonzero_duc: Option<u64>,
    /// REDUCE as last logged in rf.log (a change is logged once, whatever set it)
    pub reduce_logged: bool,
    /// B10.5: the start of the DUC FIFO underflow of a PTT transmission (None: no underflow)
    pub underflow_since: Option<u64>,
    /// DUC-specific byte 59, the RX attenuator during TX (Table B10-1), an RF-path field once P-RF-4 is set
    /// (spec ef61499): the value in force and one deferred to the end of the transmission
    pub rx_att: Option<u8>,
    pub rx_att_pending: Option<u8>,
    /// 0107 (a): at a start, the PA temperature inhibit is set if the first reading is at or above T3 minus the
    /// hysteresis (Table A3-2, PA temperature, recovery)
    pub first_reading_due: bool,
    /// 0099, 0100: the antenna (1-based) and ATU_MODE in force, RX-side settings of `rx_side_host` (A3.6, B5.4)
    pub antenna: u8,
    pub atu_mode: u8,
    pub rx_side_host: Option<Host>,
    /// 0101: the attenuation applied (dB), one deferred to the unkey, and the preamplifier
    pub fe_att: u8,
    pub fe_att_pending: Option<u8>,
    pub preamp: u8,
    /// 0085: the drive cap set at the key (None: no cap)
    pub drive_cap: Option<u8>,
    /// 0105: the measurement flag's cap (mW PEP; 0: no flag), and whether it was set since the last reset
    pub meas_cap_mw: u32,
    pub meas_set_since_reset: bool,
    /// 0105 item 4 (spec a321d95): the flag's drive cap (P2 drive scale 0-255), applied until P-PWR-1 is stored
    pub meas_drive_cap: u8,
    /// the drive in force at the last PA push (pa.observe `drive`, model only)
    pub last_drive: u8,
    /// the High Priority packet being applied resynchronises the numbering: its 0->1 edge is ignored (B11.6a)
    pub hp_no_edge: bool,
}

/// flash.log (format v1.8, model): the model's flash writes in the shape of the emulator's flash controller log:
/// (t_us, kind "erase" | "program", address, len, boot); sector = (address - 0x0800_0000) / 128 KiB, one bank.
#[derive(Debug, Clone, Default)]
pub struct FlashLog {
    pub entries: Vec<(u64, &'static str, u32, u32, u32)>,
    pub dropped: usize,
}

/// flash.log's cap: entries above it are counted as dropped (format v1.8).
pub const FLASHLOG_CAP: usize = 100_000;

/// net.log (format v1.6, model): every datagram the model takes (to_radio, at the time on_datagram gets) and sends
/// (from_radio, at the send), on the model's clock (hw.observe t_us): (t_us, to_radio, radio port, peer, length, head).
#[derive(Debug, Clone, Default)]
pub struct NetLog {
    /// (t_us, to_radio, radio port, peer, length, head: the first 16 bytes, or the whole datagram on port 7251)
    pub entries: Vec<(u64, bool, u16, Host, usize, Vec<u8>)>,
    pub dropped: usize,
}

/// net.log's cap: entries above it are counted as dropped (a dropped entry fails the test, format v1.6).
pub const NETLOG_CAP: usize = 200_000;

impl NetLog {
    pub fn add(&mut self, t: u64, to_radio: bool, port: u16, peer: Host, data: &[u8]) {
        if self.entries.len() >= NETLOG_CAP {
            self.dropped += 1;
            return;
        }
        // the management datagrams whole (T-A1-93 judges a retransmission's payload), the rest their head
        let keep = if port == crate::codes::port::MGMT { data.len() } else { data.len().min(16) };
        self.entries.push((t, to_radio, port, peer, data.len(), data[..keep].to_vec()));
    }
}

/// key.log (format v1.5): changes of the keyed state and High Priority packets as received.
#[derive(Debug, Clone, Default)]
pub struct KeyLog {
    pub key: Vec<(u64, bool)>,
    pub hp: Vec<(u64, u32, u8, u8)>,
}

/// Calibration set (A1.12, Annex M Table M-5).
#[derive(Debug, Clone)]
pub struct Calibration {
    pub id: [u8; 32],
    pub date: u32,
    pub source: String,
    pub entries: Vec<(String, Vec<u8>)>,
}

/// Parameters the freeze rule of Annex P names: groups P-RF, P-PWR, P-SEN, P-TIM, and P-TX-1,
/// P-ATU-1, P-ANT-1 (Table P-1).
/// Annex P freeze rule (0096, 0102): P-SEN-1 to P-SEN-4 and P-SEN-6; P-SEN-5 (the receive level, level 2) is not in it.
pub const FREEZE_SET: [&str; 19] = [
    "P-RF-1", "P-RF-2", "P-RF-3", "P-RF-4", "P-RF-5", "P-PWR-1", "P-PWR-2", "P-PWR-3", "P-PWR-4",
    "P-PWR-5", "P-SEN-1", "P-SEN-2", "P-SEN-3", "P-SEN-4", "P-SEN-6", "P-TIM-1", "P-TIM-2",
    "P-TX-1", "P-ATU-1",
];

/// 0094 (b) items 2 and 6: the unit ids, the only ones a calibration set may hold (P-SEN-3, P-RF-2 and, spec
/// 7de364e, P-SEN-6 "unit or board" until a spec change marks them board); the others are board values the build
/// holds or ids marked "-", never data of a set.
/// 0122 (accepted 6 Dec 2026): P-ATU-1 is a board value, held by the build (build_patu1), never data of a set.
pub const UNIT_IDS: [&str; 8] = ["P-RX-2", "P-SEN-1", "P-SEN-5", "P-PWR-1", "P-PWR-5", "P-SEN-3", "P-RF-2", "P-SEN-6"];
/// Annex P freeze rule as amended by 0042 (P-RX-2) and 0050 (P-SYS-9).
pub const FREEZE_EXTRA: [&str; 3] = ["P-ANT-1", "P-RX-2", "P-SYS-9"];
/// Every parameter id of Table P-1.
pub const ALL_PARAMS: [&str; 38] = [
    "P-RF-1", "P-RF-2", "P-RF-3", "P-RF-4", "P-RF-5", "P-ANT-1", "P-ATU-1", "P-PWR-1",
    "P-PWR-2", "P-PWR-3", "P-PWR-4", "P-PWR-5", "P-SEN-1", "P-SEN-2", "P-SEN-3", "P-SEN-4",
    "P-SEN-5", "P-TIM-1", "P-TIM-2", "P-NET-1", "P-NET-2", "P-NET-3", "P-SYS-1", "P-SYS-2",
    "P-SYS-3", "P-SYS-4", "P-SYS-5", "P-SYS-6", "P-SYS-7", "P-SYS-8", "P-SYS-9", "P-SYS-10", "P-RX-1", "P-RX-2",
    "P-TX-1", "P-L2-1", "P-L2-2", "P-L2-3",
];

impl Calibration {
    pub fn has(&self, id: &str) -> bool {
        self.entries.iter().any(|(k, _)| k == id)
    }
    /// Complete for the freeze rule (Annex P): every FREEZE_SET parameter and P-ANT-1.
    pub fn complete(&self) -> bool {
        FREEZE_SET.iter().all(|p| self.has(p)) && FREEZE_EXTRA.iter().all(|p| self.has(p))
    }
    /// The set's part of the freeze rule: under 0094 (b) every unit id of the rule (the build holds the rest, A1.12
    /// item 3 as 0094 items 4 and 6 word it); else complete().
    pub fn complete_for(&self, p94: bool) -> bool {
        if !p94 {
            return self.complete();
        }
        FREEZE_SET.iter().chain(FREEZE_EXTRA.iter()).filter(|p| UNIT_IDS.contains(p))
            .all(|p| self.has(p))
    }
    /// The simulated set, unit ids only under 0094 (b) (a set may hold nothing else, 0094 point 6).
    pub fn simulated_for(p94: bool) -> Self {
        let mut c = Self::simulated();
        if p94 {
            // unit ids only (0094 point 6; P-ATU-1 a board value since 0122), each in its encoding: a test that reads
            // this set back and writes it again (a put-back) gets 0
            c.entries.retain(|(k, _)| UNIT_IDS.contains(&k.as_str()));
        }
        c
    }
    /// A simulated complete set, for `--tx unlocked` (Annex P "Tests": simulated values).
    pub fn simulated() -> Self {
        // P-RX-2 in the encoding of Table P-1 (0060), and the values of Tables P-2 to P-4 (0095, 0106; branch
        // tb/proposed) in theirs, so that a SET_CALIBRATION of this set (a test's put-back) decodes whatever switches
        // the model runs with; the others have no encoding: one byte each
        let v = |p: &str| if p == "P-RX-2" { crate::prx2::simulated() }
                          else { crate::encodings::simulated(p).unwrap_or_else(|| vec![1]) };
        let mut entries: Vec<(String, Vec<u8>)> = FREEZE_SET.iter().map(|p| (p.to_string(), v(p))).collect();
        entries.extend(FREEZE_EXTRA.iter().map(|p| (p.to_string(), v(p))));
        Calibration { id: [0; 32], date: 0, source: "refmodel simulated".into(), entries }.with_content_id()
    }
    /// The set as a SET_CALIBRATION payload carries it (Table M-1: date, source length, source, then the entries of
    /// Table M-5 in order: id length, id, value length u16, value).
    pub fn payload(&self) -> Vec<u8> {
        let mut p = self.date.to_be_bytes().to_vec();
        p.push(self.source.len() as u8);
        p.extend_from_slice(self.source.as_bytes());
        for (id, v) in &self.entries {
            p.push(id.len() as u8);
            p.extend_from_slice(id.as_bytes());
            p.extend_from_slice(&(v.len() as u16).to_be_bytes());
            p.extend_from_slice(v);
        }
        p
    }
    /// The id the spec gives a set (GET_CALIBRATION: the SHA-256 of the set), as SET_CALIBRATION computes it from its
    /// payload. The preloaded sets carried placeholder ids (0x5A, 0x52 repeated) until 6 Dec 2026, so restoring one
    /// gave another id and a host read the restore as not confirmed (ctl's rehearsal).
    pub fn with_content_id(mut self) -> Self {
        self.id = crate::crypto::sha256(&self.payload());
        self
    }
    /// A simulated set that holds only P-RX-2: DDC0 offered, TX still frozen.
    pub fn simulated_rx() -> Self {
        Calibration { id: [0; 32], date: 0, source: "refmodel simulated (P-RX-2 only)".into(),
                      entries: vec![("P-RX-2".into(), crate::prx2::simulated())] }.with_content_id()
    }
}

/// The model's simulated MCU unique device id (96 bits; [HIS] HIS 40 names the id, its value is per unit).
pub const DEVICE_ID: [u8; 12] = [0x47, 0x37, 0x32, 0x35, 0x30, 0x2D, 0x4D, 0x4F, 0x44, 0x45, 0x4C, 0x31];

/// 0117: the fallback address, a fixed function of the device id: a locally administered unicast address (first
/// byte 0x02: bit 1 set, bit 0 clear), then five bytes folded from the id.
pub fn fallback_mac() -> [u8; 6] {
    let mut m = [0x02, 0, 0, 0, 0, 0];
    for (i, b) in DEVICE_ID.iter().enumerate() {
        m[1 + i % 5] ^= b.rotate_left(i as u32 % 8);
    }
    m
}

pub fn phase_to_hz(p: u32) -> f64 {
    p as f64 * DSP_CLOCK_HZ as f64 / 4_294_967_296.0
}

impl Radio {
    /// The vendor path through the controller puts this firmware back (A1.8a item 9; the vendor.install fixture): a
    /// fresh radio without a secret, its first-secret window open. The bench's observers (key.log, net.log, net.drop,
    /// flash.log) are the test's, not the radio's, and go on: a fresh radio lost them, so the run-wide flash rules
    /// at the test's end got "flash.log not started" and T-A1-54 and -55 ended as a skip with every check passed.
    pub fn vendor_install(&mut self, now: u64) {
        let keep = (self.keylog.take(), self.netlog.take(), self.net_drop.take(), self.flashlog.take());
        *self = Radio::new(self.cfg.clone(), now);
        (self.keylog, self.netlog, self.net_drop, self.flashlog) = keep;
    }

    pub fn new(cfg: Config, now: u64) -> Self {
        let cfg_mac = cfg.mac;
        let (rf_off_us, settle_first) = (cfg.t_rf_off_ms * MS, cfg.relays_settle);
        let cal = if cfg.calibrated {
            Some(Calibration::simulated_for(true))
        } else if cfg.rx_params {
            Some(Calibration::simulated_rx())
        } else {
            None
        };
        let record = cap::build(&cfg, cal.as_ref().map_or(false, |c| c.complete_for(true)) && cfg.build_pwr2 && cfg.build_patu1, cal.as_ref().map_or(false, |c| c.has("P-RX-2")));
        let persistent = [cfg.builtin_tx_time_ms, cfg.builtin_fwd_power_mw, cfg.builtin_swr_s2,
                          cfg.builtin_pa_temp_t3_mc];
        let mut r = Radio {
            app: App::Own,
            cfg,
            now,
            booted_at: now,
            record,
            session: None,
            setup: Lru::new(4),
            last_owner: None,
            carried: None,
            counters_continue: false,
            seq: HashMap::new(),
            token: 0,
            token_n: 0,
            arm: ArmState { drop: drop::RESET, ..Default::default() },
            tx: TxState::default(),
            mode_class: 0,
            keyed_timeout_ms: 500,
            session_limits: [0; 4],
            persistent_limits: persistent,
            write_rejects: 0,
            update_in_progress: false,
            reset_pending: false,
            fwd_reduce_since: None,
            fwd_inside_since: None,
            fwd_reduce_held: false,
            link_mbit: 100,
            stats: HashMap::new(), // GET_STATS lists the names of Table M-6 at 0 without an entry here
            drop_log: HashMap::new(),
            duc_foreign_log: HashMap::new(),
            last_owner_duc: None,
            ddc0_paused: false,
            ddc0_applied: None,
            ddc0_held: false,
            frame_fault: false,
            ddc0_short: false,
            ddc0_wait_since: None,
            addr: (Ipv4Addr::UNSPECIFIED, Ipv4Addr::UNSPECIFIED), // set below
            log: Vec::new(),
            log_seq: 0,
            log_corrupt: None,
            commanded: None,
            reset_cause: 1,
            flash_delay: (0, 0),
            store_full: false,
            c3_lost: false,
            c3_unreadable: false,
            setip_reset_due: false,
            ch394_mac: cfg_mac,
            rx_counter: None,
            arm_due: None,
            rf_test: None,
            rf_latches_written: false,
            rf_test_latches: None,
            c3_zero_due: false,
            next_flags: None,
            hw: Hw::default(),
            scheduled: Vec::new(),
            old_owner_notice: None,
            takeover_log: HashMap::new(),
            lim_disc: Limiter::new(S, 10, 50),
            lim_cap: Limiter::new(S, 1, 10),
            lim_notowner: Limiter::new(100 * MS, 1, usize::MAX),
            lim_link: Limiter::new(100 * MS, 1, usize::MAX),
            lim_link_total: Limiter::new(S, usize::MAX, 10),
            lim_update: Limiter::new(100 * MS, 1, usize::MAX),
            last_unasked: HashMap::new(),
            mgmt: Some(Mgmt::new(now)),
            resets: 0,
            cal,
            cal_unheld: Vec::new(),
            keyer: Keyer::new(keyer::Settings { iambic: false, mode_b: false, strict: false, speed: 0, weight: 50 }),
            keylog: None,
            netlog: None,
            net_drop: None,
            flashlog: None,
            sensors: Default::default(),
            plaus: [None; 5],
            plaus_fault: false,
            plaus_unread_since: None,
            faults: Default::default(),
            pa: Default::default(),
            duc_fifo: Default::default(),
            rf: crate::rfpath::RfPath { t_rf_off_us: rf_off_us, settle_first,
                                        ..Default::default() },
            cw_hold: None,
            ptt_cw: false,
            ptt_cw_ready: false,
            ptt_cw_block: false,
            tlm_next: None,
            tlm_fast_next: None,
            last_1027_read: None,
            hang_until: None,
            keyer_ends: false,
            straight_delta: None,
            cw_off_at: None,
            last_unkey_at: None,
            last_nonzero_duc: None,
            reduce_logged: false,
            underflow_since: None,
            rx_att: None,
            rx_att_pending: None,
            first_reading_due: true, // 0107 (a): every start judges the first reading
            antenna: 1,
            atu_mode: 0,
            rx_side_host: None,
            fe_att: 0,
            fe_att_pending: None,
            preamp: 0,
            drive_cap: None,
            meas_cap_mw: 0,
            meas_set_since_reset: false,
            meas_drive_cap: 0,
            last_drive: 0,
            hp_no_edge: false,
            atu: Atu::default(),
            fw: Firmware { running: 1, slots: [None, None], trial: None, rolled_back: false, sim_net_down: false,
                           trial_net_down: false },
            nonowner_seq: 0,
            old_seq: 0,
        };
        r.addr = (r.cfg.ip, r.cfg.netmask);
        r.new_token();
        // the factory image in slot A, confirmed
        r.fw.slots[0] = Some(Image { version: r.cfg.fw, len: 0, sha: [0; 32], good: true, integ: 1, corrupt: false });
        r.logf("start after power-on: log lost");
        r.choose_mac();
        r.check_stored_set();
        r
    }

    /// 0117 (B3.6) at every start: the CH394's address is used as it is unless it is all zeros, all ones or a group
    /// address (bit 0 of the first byte); then a locally administered unicast address (first byte bit 1 set, bit 0
    /// clear) from the unit's device id by a fixed function, the same at every start; the fallback logged once per
    /// start with the rejected value (A1.7).
    pub fn choose_mac(&mut self) {
        let c = self.ch394_mac;
        let usable = c != [0; 6] && c != [0xFF; 6] && c[0] & 1 == 0;
        self.cfg.mac = if usable {
            c
        } else {
            let m = fallback_mac();
            let hex = |b: &[u8; 6]| b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":");
            self.logf(&format!("network: CH394 MAC {} not usable, fallback {} used (0117)", hex(&c), hex(&m)));
            m
        };
    }

    /// A1.12 item 1: whether a set's entry decodes on this build: encodings::decodes, and P-RX-2's entries matched to
    /// the offered rates (prx2::decode_offered, spec d62e87bf).
    pub fn entry_decodes(&self, id: &str, v: &[u8]) -> bool {
        if id == "P-RX-2" {
            return crate::prx2::decode_offered(v, self.cfg.ddc_rates).is_some();
        }
        crate::encodings::decodes(id, v)
    }

    /// 0119: whether a set's entry keeps the rules that join it to this build's board values. Today one: P-SEN-3's
    /// threshold (its first u32, mW) at or below P_rf_off while the build's P-RF-3 is in mode 0.
    pub fn build_rules_ok(&self, id: &str, v: &[u8]) -> bool {
        match (id, self.cfg.build_prf3) {
            ("P-SEN-3", Some((0, p_rf_off))) if v.len() >= 4 => u32::from_be_bytes([v[0], v[1], v[2], v[3]]) <= p_rf_off,
            _ => true,
        }
    }

    /// 0120 at every start: each stored entry checked as SET_CALIBRATION would check it now (decoding and 0119's
    /// rules); a failing one counts as not held, logged once per start with its id; the set is kept as stored.
    pub fn check_stored_set(&mut self) {
        let bad: Vec<String> = self.cal.as_ref().map_or(Vec::new(), |c| c.entries.iter()
            .filter(|(k, v)| !(self.entry_decodes(k, v) && self.build_rules_ok(k, v)))
            .map(|(k, _)| k.clone()).collect());
        for k in &bad {
            self.logf(&format!("calibration: stored {k} not accepted by this build: not held (0120)"));
        }
        self.cal_unheld = bad;
        self.rebuild_record();
    }

    /// The stored set as held: without the entries this build does not accept (0120).
    fn held_cal(&self) -> Option<Calibration> {
        self.cal.as_ref().map(|c| {
            let mut h = c.clone();
            h.entries.retain(|(k, _)| !self.cal_unheld.contains(k));
            h
        })
    }

    /// Stop everything for an update (A1.8; 0022 §10): the P2 session ends, the arm drops with
    /// MAINTENANCE, the streams stop; the state lasts until a restart.
    pub fn begin_update(&mut self, out: &mut Vec<Tx>) {
        self.update_in_progress = true;
        if self.session.is_some() {
            self.end_session(drop::MAINTENANCE, false, out);
        }
        self.logf("update started: session ended, streams stopped");
    }

    /// The boot stage after a reset: a trial image that has not confirmed itself is rolled back
    /// (A1.8 U-6; 0044); it keeps tag 9 = 1 (0067: tag 9 is integrity, tag 10 the rollback).
    /// Then the image check before the start (0067 item 3): a trial slot that fails it gives the
    /// previous image; a confirmed active slot that fails it gives the other slot if that one
    /// counts as good, without a trial; the other slot is judged at each start (item 4). Returns
    /// the lines the boot stage writes after the start entry (0068).
    fn boot_choice(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        self.fw.trial_net_down = false;
        if self.fw.trial.is_some() {
            self.fw.trial = None;
            self.fw.running = self.fw.other();
            self.fw.rolled_back = true;
            lines.push(format!("boot: rollback to slot {} (trial not confirmed)", if self.fw.running == 1 { "A" } else { "B" }));
        }
        let name = |s: u8| if s == 1 { "A" } else { "B" };
        let run = self.fw.running;
        let bad_run = self.fw.running_image().map_or(false, |i| i.corrupt);
        if bad_run {
            if let Some(i) = self.fw.slots[(run - 1) as usize].as_mut() {
                i.integ = 2;
            }
            let other_good = self.fw.other_image().map_or(false, |i| i.integ == 1 && !i.corrupt);
            if other_good {
                self.fw.running = self.fw.other();
                self.fw.rolled_back = true;
                lines.push(format!("boot: slot {} refused: integrity", name(run)));
                lines.push(format!("boot: fallback to slot {} (active slot refused, no trial)", name(self.fw.running)));
            } else {
                // neither slot passes: the safe state, no network (not modelled further; T-A1-90
                // runs on an emulator)
                lines.push(format!("boot: slot {} refused: integrity", name(run)));
            }
        }
        // each slot judged at this start: a changed one 2, an unchanged one with a record 1
        for i in self.fw.slots.iter_mut().flatten() {
            i.integ = if i.corrupt { 2 } else { 1 };
        }
        lines
    }

    /// The boot stage starts the running slot as a trial, or refuses it (0067, 0068).
    pub fn start_trial(&mut self) {
        if !self.refuse_trial() {
            self.logf(&format!("boot: trial of slot {} started", if self.fw.running == 1 { "A" } else { "B" }));
        }
    }

    /// The boot stage's refusal of a trial slot that fails the image check (0067 item 3.1).
    fn refuse_trial(&mut self) -> bool {
        let name = |s: u8| if s == 1 { "A" } else { "B" };
        let s = self.fw.running;
        if self.fw.trial.is_some() && self.fw.running_image().map_or(false, |i| i.corrupt) {
            if let Some(i) = self.fw.slots[(s - 1) as usize].as_mut() {
                i.integ = 2;
            }
            self.fw.trial = None;
            self.fw.running = self.fw.other();
            self.fw.rolled_back = true;
            self.logf(&format!("boot: slot {} refused: integrity", name(s)));
            self.logf(&format!("boot: rollback to slot {} (slot {} refused)", name(self.fw.running), name(s)));
            return true;
        }
        false
    }

    /// Self-confirmation of a trial image (0044): 10 s running with the network up (always up in
    /// the model) and no class 2 fault (not modelled).
    fn confirm_trial(&mut self) {
        if let Some(t) = self.fw.trial {
            if !self.fw.trial_net_down && self.now >= t + 10 * S {
                self.fw.trial = None;
                if let Some(img) = self.fw.slots[(self.fw.running - 1) as usize].as_mut() {
                    img.good = true;
                }
                self.logf("trial image confirmed");
            }
        }
    }

    // ---------- helpers ----------
    /// Record `tx` bit 4 as published in the record (constant within a session, B4.7).
    pub fn tx_calibrated(&self) -> bool {
        self.record[0x20] & (1 << 4) != 0
    }
    /// TX may arm and key: calibrated (`tx` bit 4), or a measurement build with its flag set (0105; bit 4 stays 0).
    pub fn tx_may_key(&self) -> bool {
        self.tx_calibrated() || self.meas_flag()
    }
    pub fn meas_flag(&self) -> bool {
        self.cfg.measurement_build && self.meas_cap_mw > 0
    }
    /// 0105: the flag is cleared at every reset, session end and fault entry, and the clear is logged.
    pub fn meas_clear(&mut self, why: &str) {
        if self.meas_cap_mw > 0 {
            self.meas_cap_mw = 0;
            self.logf(&format!("measurement flag cleared ({why})"));
            // 0124 point 4: DUC I&Q discarded again (B10.7) and the DUC FIFO emptied
            if !self.tx_calibrated() {
                self.duc_fifo.clear();
            }
        }
    }

    /// 0124 point 3: a measurement build's provisional P-TIM-2 (until P-TIM-2 is set; the model's measurement build
    /// stands for a build before the measurements): the underrun time is the KEYED_TIMEOUT in force and the FIFO
    /// while keyed holds the unkeyed depth, 4800 samples.
    pub fn provisional_ptim2(&self) -> bool {
        self.cfg.measurement_build
    }
    /// 0105: the maximum of tx_band entry `i` (mW PEP, the record's field), 0 for a band without one.
    pub fn band_max_mw(&self, i: usize) -> u32 {
        (self.record[0x22 + 3 * i + 2] >> 16) * 100
    }
    /// 0105: the cap in force on the band in use: the lower of the flag's cap and that band's maximum; 0128: at
    /// 50 MHz the flag's cap itself (the band's 0 W maximum of 0079 does not apply under the flag).
    fn meas_cap_band_mw(&self) -> Option<f64> {
        if !self.meas_flag() {
            return None;
        }
        let band = crate::rfpath::state_of(self.duc_hz(), &cap::TX_BANDS) as usize;
        if band >= 1 && self.meas_50(band - 1) {
            return Some(self.meas_cap_mw as f64);
        }
        let bm = if band >= 1 { self.band_max_mw(band - 1) } else { 0 };
        Some(self.meas_cap_mw.min(bm) as f64)
    }
    /// 0128: tx_band entry `b` is the 50 MHz one and the measurement flag is set (a measurement build): its 0 W
    /// (0079: the record, GET_CONFIG tag 8, the C-3 check; unchanged) neither closes it (0084) nor caps it; the
    /// flag's cap is the cap in force there. With the flag cleared it is closed as before.
    pub fn meas_50(&self, b: usize) -> bool {
        self.meas_flag() && cap::TX_BANDS.get(b).map_or(false, |(lo, _)| *lo >= 50_000_000)
    }
    /// 0105 item 4 (spec a321d95): while the flag is set and the stored set holds no P-PWR-1, the drive in force is
    /// at most the flag's drive cap (at most 25 at the first setting after a reset); with P-PWR-1, 0085 caps it.
    fn meas_drive(&self, d: u8) -> u8 {
        if self.meas_flag() && !self.has_param("P-PWR-1") { d.min(self.meas_drive_cap) } else { d }
    }
    /// S2 and T3 known (P-PWR-2): held by the calibration set, or under 0094 (b) by the build alone.
    pub fn holds_s2_t3(&self) -> bool {
        self.cfg.build_pwr2
    }
    /// Whether a value is held: under 0094 (b) a unit id by the set, P-PWR-2 by the build (build_pwr2), any other
    /// board id by the build (built in); else by the set.
    pub fn holds(&self, id: &str) -> bool {
        if UNIT_IDS.contains(&id) {
            return self.has_param(id);
        }
        match id {
            "P-PWR-2" => self.cfg.build_pwr2,
            "P-RF-3" => self.cfg.build_prf3.is_some(),
            "P-ATU-1" => self.cfg.build_patu1, // 0122: a board value the build holds
            _ => true,
        }
    }
    /// The raw words of the five simulated sensors (SIM_CONV order: forward, reverse, PA temperature, supply, current)
    /// as read now: the sensors' values through SIM_CONV, with --sensor-noise on forward and reverse power.
    pub fn raw_words(&self) -> [u16; 5] {
        let s = self.sensors.seen(self.hw.tx_levels);
        let vals = [s.fwd_mw as i64, s.refl_mw as i64, s.pa_temp_mc as i64, s.supply_mv as i64, s.current_ma as i64];
        let mut w = [0u16; 5];
        for (i, v) in vals.iter().enumerate() {
            w[i] = crate::safety::raw_of(crate::safety::SIM_CONV[i].0, *v);
        }
        if self.cfg.sensor_noise > 0 {
            let n = self.cfg.sensor_noise as u64 + 1;
            let k = self.now / MS;
            w[0] = w[0].saturating_add(((k.wrapping_mul(2_654_435_761) >> 7) % n) as u16);
            w[1] = w[1].saturating_add(((k.wrapping_mul(40_503) >> 3) % n) as u16);
        }
        w
    }

    /// The read period of a sensor (kind and index as 0098), in us: the build's P-SEN-2 where it names the sensor
    /// (Table P-4: read period in us), else 10 ms. GET_SENSORS_RAW gives the time of the last read on this clock.
    pub fn read_period_us(&self, kind: u8, index: u8) -> u64 {
        crate::encodings::sen2(&crate::encodings::simulated("P-SEN-2").unwrap_or_default()).iter()
            .find(|e| e.kind == kind && e.index == index)
            .map(|e| e.read_us as u64)
            .unwrap_or(10 * MS)
    }

    /// PA temperature sensor 0's law from the stored P-SEN-6 (Table P-4; 0102 point 4), if it gives one.
    pub fn pa_temp_law(&self) -> Option<crate::encodings::Law> {
        if !self.has_param("P-SEN-6") {
            return None;
        }
        let v = self.cal.as_ref()?.entries.iter().find(|(k, _)| k == "P-SEN-6")?.1.clone();
        crate::encodings::sen6(&v)?.into_iter().find(|(p, _)| *p == (2, 0)).map(|(_, l)| l)
    }
    /// Values that need the calibration set (A1.12 item 4): S2 and T3 are part of P-PWR-2.
    pub fn has_param(&self, id: &str) -> bool {
        self.cal.as_ref().map_or(false, |c| c.has(id)) && !self.cal_unheld.iter().any(|k| k == id)
    }
    /// Rebuild the record after a calibration change; only while no session runs (A1.12 item 1).
    pub fn rebuild_record(&mut self) {
        // 0094 (b): tx bit 4 needs the unit values in the set and the board values in the build
        let complete = self.held_cal().map_or(false, |c| c.complete_for(true)) && self.cfg.build_pwr2 && self.cfg.build_patu1;
        self.record = cap::build(&self.cfg, complete, self.has_param("P-RX-2"));
        // 0095: a P-SEN-1 of Table P-2 fills cal_info, cal_supply_c, cal_power and coupler (B4.8; B4.7)
        let sen1 = self.cal.as_ref().and_then(|c| c.entries.iter().find(|(k, _)| k == "P-SEN-1"))
            .and_then(|(_, v)| crate::encodings::sen1(v));
        if let Some(s) = sen1 {
            self.record[0x57] = s.cal_info();
            self.record[0x58] = s.supply_c;
            for (i, set) in s.sets.iter().enumerate() {
                for (k, c) in set.iter().enumerate() {
                    self.record[0x59 + 6 * i + k] = *c;
                }
            }
            self.record[0xBB] = s.coupler as u32;
        }
    }
    /// A counter: a name of Table M-6, or one of the model's own (at most 16 characters, Table M-1).
    /// B11.10 (0020 §28): the CH394 reports an ICMP port unreachable (GINT UNREACH, UNIP, UNPORT; [CH394] 7.1.7) for a
    /// destination the radio sent to. For the owner's port: logged and counted (icmp_unreach), and the session does
    /// not end. Another destination: logged only. The model's stand-in for the CH394's report (fixture icmp.unreach).
    pub fn icmp_unreach(&mut self, ip: Ipv4Addr, port: u16) {
        let owner = self.session.as_ref().map(|s| s.owner);
        if owner.map_or(false, |o| *o.ip() == ip && o.port() == port) {
            self.count("icmp_unreach");
            self.logf(&format!("ICMP port unreachable for the owner {ip}:{port}: logged, the session kept (B11.10)"));
        } else {
            self.logf(&format!("ICMP port unreachable for {ip}:{port} (not the owner)"));
        }
    }

    pub fn count(&mut self, what: &str) {
        debug_assert!(what.len() <= 16, "counter name {what}");
        *self.stats.entry(what.to_string()).or_insert(0) += 1;
    }
    pub fn count_n(&mut self, what: &str, n: u64) {
        if n > 0 {
            *self.stats.entry(what.to_string()).or_insert(0) += n;
        }
    }
    /// B11.1: a discarded packet is counted per port, the reason logged at most once per second per
    /// port and reason (0074).
    pub fn discard(&mut self, port: u16, reason: &'static str) {
        self.count(&format!("drop_{port}"));
        if self.drop_log.get(&(port, reason)).map_or(true, |t| self.now >= t + S) {
            self.drop_log.insert((port, reason), self.now);
            self.logf(&format!("drop on port {port}: {reason}"));
        }
    }
    /// B11.6 (0078): a number newer than the newest one of the session by 2 to 2^31 - 1 is a gap and
    /// counts once; the same or an older one changes nothing. On port 1027 the number 0 takes no part
    /// and 0xFFFFFFFF to 1 is a difference of 1.
    fn gap(&mut self, port: u16, n: u32) {
        let k = (port == port::DUC_IQ) as usize;
        if k == 0 && n == 0 {
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        let Some(p) = s.rx_seq[k] else {
            s.rx_seq[k] = Some(n);
            return;
        };
        let d = if k == 0 && (p, n) == (u32::MAX, 1) { 1 } else { n.wrapping_sub(p) };
        if d == 0 || d >= 1 << 31 {
            return;
        }
        s.rx_seq[k] = Some(n);
        if d > 1 {
            self.count(if k == 1 { "gap_1029" } else { "gap_1027" });
        }
    }
    pub fn logf(&mut self, msg: &str) {
        let up = (self.now - self.booted_at) / MS;
        self.log.push((self.log_seq, up, msg.to_string()));
        self.log_seq += 1; // the first entry after a power loss is 0 (0068)
        if self.log.len() > 512 {
            self.log.remove(0);
        }
    }
    pub fn own_subnet(&self, ip: Ipv4Addr) -> bool {
        in_subnet(ip, self.cfg.ip, self.cfg.netmask)
    }
    /// Model fixture seq.set (T-B6-07): the next sequence number of a local port's counter.
    pub fn set_seq(&mut self, port: u16, value: u32) {
        self.seq.insert(port, value);
    }
    fn next_seq(&mut self, port: u16) -> u32 {
        let c = self.seq.entry(port).or_insert(0);
        let v = *c;
        *c = c.wrapping_add(1);
        v
    }
    /// model fixture token.set (T-B8-17): the stored boot counter (the next start increments it) and the per-boot
    /// counter (the next token is made from n + 1); None leaves one as it is
    pub fn set_token_counters(&mut self, boot_counter: Option<u32>, n: Option<u32>) {
        if let Some(b) = boot_counter {
            self.cfg.boot_counter = b;
        }
        if let Some(n) = n {
            self.token_n = n;
        }
    }
    pub fn new_token(&mut self) {
        // B10.2 item 5: boot counter in the upper half, a per-boot counter in the lower half.
        loop {
            self.token_n = self.token_n.wrapping_add(1);
            let t = (self.cfg.boot_counter & 0xFFFF) << 16 | (self.token_n & 0xFFFF);
            if t != 0 && t != 0xFFFF_FFFF && t != ARM_MAGIC && t != self.token {
                self.token = t;
                return;
            }
        }
    }
    /// A flash erase or program in flash.log where it runs (A1.8: the update writes the other slot; the store writes
    /// sectors 6 and 7; nothing writes sector 0 or the option bytes).
    pub fn flash_event(&mut self, kind: &'static str, address: u32, len: u32) {
        let (t, boot) = (self.now, self.cfg.boot_counter);
        if let Some(l) = self.flashlog.as_mut() {
            if l.entries.len() >= FLASHLOG_CAP {
                l.dropped += 1;
            } else {
                l.entries.push((t, kind, address, len, boot));
            }
        }
    }
    pub fn armed(&self) -> bool {
        self.arm.state != 0
    }
    /// The PA bias DAC codes of channels 2, 7 and 8 (HIS 85): while keyed P-PWR-5 from the stored calibration set,
    /// also an incomplete one, 0 with no P-PWR-5 in it; unkeyed 0 (A3.6; 0112; Annex P "Measurement build").
    pub fn bias_codes(&self) -> [u16; 3] {
        if !self.tx.keyed {
            return [0; 3];
        }
        self.cal.as_ref()
            .and_then(|c| c.entries.iter().find(|(k, v)| k == "P-PWR-5" && v.len() == 6))
            .map_or([0; 3], |(_, v)| [be16(v, 0), be16(v, 2), be16(v, 4)])
    }
    pub fn tx_state_word(&self) -> u32 {
        let pa_disabled = !self.session.as_ref().and_then(|s| s.s.general.as_ref()).map_or(false, |g| g.pa_enable());
        (self.tx.keyed as u32)
            | ((self.faults.status & 0xFFFF != 0) as u32) << 1
            | (self.reducing() as u32) << 2 // REDUCE active: SWR, temperature, supply or forward power
            | (self.tx.outside as u32) << 3
            | ((self.faults.inhibit != 0) as u32) << 5
            | (pa_disabled as u32) << 4
            | (self.tx.source as u32) << 8
            | (self.tx.unkey as u32) << 16
            | (self.tx.limit as u32) << 24
    }
    pub fn watchdog_state(&self) -> u32 {
        let s = self.session.as_ref();
        let g = s.and_then(|s| s.s.general.as_ref());
        // 0039: bit 0 reads 0 and bit 1 reads 1 while bit 2 (no General packet yet) is set. "Yet" is this session:
        // a General carried from an ended session (B5.4, byte 38 bit 0 not carried) is no General of this one, so a
        // restart by a run bit read before the host's new General shows the watchdog in force, as it is.
        let none = !s.map_or(false, |s| s.s.general_seen);
        let written = !none && g.map_or(false, |g| g.wd_bit());
        let effective = none || written || self.armed();
        (written as u32) | (effective as u32) << 1 | (none as u32) << 2
    }
    fn reg_dest(&self) -> Option<Host> {
        let s = self.session.as_ref()?;
        let p = s.s.general.as_ref().map_or(0, |g| g.reg_dest());
        Some(SocketAddrV4::new(*s.owner.ip(), if p != 0 { p } else { s.owner.port() }))
    }
    fn reg_packet(&mut self, pairs: &[(u16, u32)]) -> Vec<u8> {
        let seq = self.next_seq(port::REGMAP);
        Self::reg_packet_seq(pairs, seq)
    }
    /// An answer to a non-owner, numbered by the non-owner counter (0051).
    fn reg_packet_nonowner(&mut self, pairs: &[(u16, u32)]) -> Vec<u8> {
        let seq = self.nonowner_seq;
        self.nonowner_seq = seq.wrapping_add(1);
        Self::reg_packet_seq(pairs, seq)
    }
    fn reg_packet_seq(pairs: &[(u16, u32)], seq: u32) -> Vec<u8> {
        let mut v = Vec::with_capacity(4 + 6 * pairs.len());
        v.extend_from_slice(&seq.to_be_bytes());
        for (a, d) in pairs {
            v.extend_from_slice(&a.to_be_bytes());
            v.extend_from_slice(&d.to_be_bytes());
        }
        v
    }
    /// Register push to the owner's register destination (B8.1, B8.2).
    /// B9.4 rates (record tlm_rates 1000, 10, 1): a snapshot of every telemetry register of Table B8-2 (slow, fast and
    /// event: 0x0300-0x0307, as present) every 1 s in one memory-mapped packet; the fast ones (0x0304-0x0306) every
    /// 10 ms while transmitting. Only in a session (the register destination).
    fn telemetry_tick(&mut self, now: u64, out: &mut Vec<Tx>) {
        if self.session.is_none() {
            self.tlm_next = None;
            self.tlm_fast_next = None;
            return;
        }
        let present = |r: &Self, a: u16| r.group_present(a) && r.read(a).is_some();
        if self.tlm_next.map_or(true, |t| now >= t) {
            let pairs: Vec<(u16, u32)> = (0x0300..=0x0307u16).filter(|a| present(self, *a))
                .map(|a| (a, self.read(a).unwrap_or(0))).collect();
            if self.tlm_next.is_some() && !pairs.is_empty() {
                self.push(&pairs, out);
            }
            self.tlm_next = Some(self.tlm_next.map_or(now + S, |t| t + S).max(now));
        }
        if self.tx.keyed {
            if self.tlm_fast_next.map_or(true, |t| now >= t) {
                let pairs: Vec<(u16, u32)> = (0x0304..=0x0306u16).filter(|a| present(self, *a))
                    .map(|a| (a, self.read(a).unwrap_or(0))).collect();
                if !pairs.is_empty() {
                    self.push(&pairs, out);
                }
                self.tlm_fast_next = Some(self.tlm_fast_next.map_or(now, |t| t).max(now.saturating_sub(10 * MS)) + 10 * MS);
            }
        } else {
            self.tlm_fast_next = None;
        }
    }

    /// hp_gap_max_us, a firmware extra after Table M-6 with fw's meaning (5223767; B2.3): the longest stretch, in us,
    /// between two passes of the main loop that read port 1027, since power-on. The model's main loop calls this at
    /// every pass that polls 1027, whether a datagram was waiting or not.
    pub fn on_1027_read(&mut self, now: u64) {
        if let Some(t) = self.last_1027_read {
            let gap = now.saturating_sub(t);
            let m = self.stats.entry("hp_gap_max_us".to_string()).or_insert(0);
            *m = (*m).max(gap);
        }
        self.last_1027_read = Some(now);
    }

    pub fn push(&mut self, pairs: &[(u16, u32)], out: &mut Vec<Tx>) {
        if let Some(dst) = self.reg_dest() {
            let data = self.reg_packet(pairs);
            out.push(Tx { src_port: port::REGMAP, dst, data });
        }
    }
    pub fn stream_status(&self) -> u32 {
        let ddc = match self.ddc0_reason() {
            0 => 0x80,
            r => r as u32,
        };
        let duc = match self.duc0_reason() {
            0 => if self.tx.keyed { 0x80 } else { 0 },
            r => r as u32,
        };
        // microphone and wideband are not offered (2), but the radio-wide reasons come first (Table B8-3 order:
        // 10, 9, 8, then 1, ..., 2): before any session all four bytes read 9
        let not_offered = if self.update_in_progress {
            sr::UPDATE
        } else if self.slow_link_first() {
            sr::LINK
        } else if self.session.is_none() {
            sr::RUN_CLEAR
        } else if self.link_mbit < 100 {
            sr::LINK
        } else {
            sr::NOT_OFFERED
        } as u32;
        let (mic, wb) = (not_offered, not_offered);
        ddc | duc << 8 | mic << 16 | wb << 24
    }
    pub fn link_status(&self) -> u32 {
        let refuse = if self.link_mbit < 100 { 1u32 } else { 0 };
        let p = self.session.as_ref().map_or(false, |s| s.port_not_honoured);
        self.link_mbit as u32 | 1 << 16 | (p as u32) << 17 | refuse << 24
    }
    /// 0142 item 1: DDC0 pauses while keyed with the owner's DUC I&Q feeding the DUC at a rate above record `ddc0_keyed_max` (0 in
    /// this model, so at every rate); STREAM_STATUS is pushed where DDC0's reason changes.
    fn set_ddc0_pause(&mut self, on: bool, out: &mut Vec<Tx>) {
        // spec ad70470b: keyed with radio-formed CW (CWX, or PTT with CW selected and break-in clear) or the tune
        // carrier the host's I&Q does not feed the DUC, so DDC0 runs
        let fed = self.tx.keyed && self.tx.source == 1 && !self.ptt_cw;
        let on = on && fed && self.record.get(0xCF).map_or(0, |v| *v) < self.ddc0_rate_ksps().unwrap_or(0);
        if on == self.ddc0_paused {
            return;
        }
        let before = self.ddc0_reason();
        self.ddc0_paused = on;
        if on {
            self.logf("DDC0 paused while keyed beside a DUC stream");
        }
        if self.ddc0_reason() != before {
            let w = self.stream_status();
            self.push(&[(reg::STREAM_STATUS, w)], out);
        }
    }

    /// 0148: DDC0's reason 17 pause on or off; STREAM_STATUS pushed where DDC0's reason changes.
    fn set_ddc0_short(&mut self, on: bool, out: &mut Vec<Tx>) {
        self.ddc0_wait_since = None;
        if on == self.ddc0_short {
            return;
        }
        let before = self.ddc0_reason();
        self.ddc0_short = on;
        self.logf(if on { "DDC0 paused: I&Q not far enough ahead (DUC FIFO below 5 ms)" } else { "DDC0 resumes after the reason 17 pause" });
        if self.ddc0_reason() != before {
            let w = self.stream_status();
            self.push(&[(reg::STREAM_STATUS, w)], out);
        }
    }

    /// 0144: the DDC0 set-up the owner asks for now (rate, DDC0 phase word), None without a session or DDC packet.
    fn ddc0_asked(&self) -> Option<(u16, u32)> {
        let s = self.session.as_ref()?;
        s.s.ddc.as_ref().map(|d| (be16(d, 18), s.s.hp.ddc0_phase))
    }

    /// 0144: applies the asked set-up in the safe state (not armed, not keyed), else holds it while it differs from the
    /// one in force (only the newest is held: the asked one); a rate not offered is refused (3), not held. Pushes
    /// STREAM_STATUS where DDC0's reason changes.
    fn ddc0_setup_step(&mut self, out: &mut Vec<Tx>) {
        let before = self.ddc0_reason();
        match self.ddc0_asked() {
            None => {
                self.ddc0_applied = None;
                self.ddc0_held = false;
            }
            Some(asked) => {
                let safe = !self.armed() && !self.tx.keyed;
                if safe || self.ddc0_applied.is_none() || !self.rate_offered(asked.0) {
                    if self.ddc0_held && safe {
                        self.logf("DDC0 set-up written in the safe state");
                    }
                    self.ddc0_held = false;
                    if (safe || self.ddc0_applied.is_none()) && self.ddc0_applied != Some(asked) {
                        self.ddc0_applied = Some(asked);
                        self.write_frame(asked.0, out);
                    }
                } else {
                    let held = self.ddc0_applied != Some(asked);
                    if held && !self.ddc0_held {
                        self.logf("DDC0 set-up waits for the safe state");
                    }
                    self.ddc0_held = held;
                }
            }
        }
        if self.ddc0_reason() != before && self.session.is_some() {
            let w = self.stream_status();
            self.push(&[(reg::STREAM_STATUS, w)], out);
        }
    }

    /// B6.1 (0042, 0146): the 0x01 configuration frame for a DDC0 set-up, from the held P-RX-2: the entry whose rate
    /// index (byte 18 bits 7:6, spec 9b27f505) is the rate's (HIS 80 reads 0, 1, 2, 3 as 384, 192, 96, 48 ksps), else
    /// the first entry (the model's
    /// simplification: a frame per set-up). Byte 0 as stored, checked again before the write: with bit 2 set (only
    /// by frame.fault, the check at the write refusing it in the set) the frame is not written and the radio enters
    /// the fault state with INTERNAL_ERROR. Each write and refusal is a log line, the bus's record on the model.
    fn write_frame(&mut self, ksps: u16, out: &mut Vec<Tx>) {
        let Some(p) = self.held_cal().and_then(|c| c.entries.iter().find(|(k, _)| k == "P-RX-2").map(|(_, v)| v.clone()))
            .and_then(|v| crate::prx2::decode(&v)) else { return };
        let idx = match ksps { 384 => 0, 192 => 1, 96 => 2, 48 => 3, _ => u8::MAX };
        let Some(r) = p.rates.iter().find(|r| r.rate_index() == idx).or(p.rates.first()) else { return };
        let mut b0 = r.byte0;
        if std::mem::take(&mut self.frame_fault) {
            b0 |= crate::prx2::TX_ENABLE;
        }
        if b0 & crate::prx2::TX_ENABLE != 0 {
            self.logf(&format!("fpga: 0x01 frame with byte 0 bit 2 set not written (rate index {}, byte 0 0x{b0:02x}; 0146)", r.rate_index()));
            self.enter_fault(crate::safety::code::INTERNAL_ERROR, out);
            return;
        }
        self.logf(&format!("fpga: 0x01 frame written: rate index {} byte 0 0x{b0:02x}", r.rate_index()));
    }

    /// A new calibration set (or none): the frame in the FPGA was written from the old P-RX-2, so the next DDC0 set-up
    /// writes it again from the new one, whatever the set-up in force (B6.1). Kept otherwise across sessions, as the
    /// FPGA keeps its configuration (the full run of ec0b531c: T-A1-112's set-up equal to the one left in force by an
    /// earlier row wrote no frame).
    pub fn frame_stale(&mut self) {
        self.ddc0_applied = None;
        self.ddc0_held = false;
    }

    /// The DDC0 rate in force (0144: the applied set-up's), else the asked one.
    fn ddc0_rate_in_force(&self) -> u64 {
        self.ddc0_applied.map(|a| a.0).or_else(|| self.ddc0_asked().map(|a| a.0)).unwrap_or(0) as u64
    }

    /// 0142, 0145: keyed with the owner's DUC I&Q feeding the DUC (PTT, not CW selected) and a DUC packet from the
    /// owner within DUC_STREAM_US: DDC0 is beside a DUC stream.
    fn ddc0_keyed_beside(&self, now: u64) -> bool {
        self.tx.keyed && self.tx.source == 1 && !self.ptt_cw
            && self.last_owner_duc.map_or(false, |t| now.saturating_sub(t) <= DUC_STREAM_US)
    }

    /// 0152 (b1): the status period beside a DUC stream: keyed by PTT (not CW selected) with a DUC packet from the
    /// owner within DUC_STREAM_US (B2.3 "Beside a DUC stream" items 1 and 2).
    fn status_beside_duc(&self, now: u64) -> bool {
        self.tx.keyed && self.tx.source == 1 && !self.ptt_cw
            && self.last_owner_duc.map_or(false, |t| now.saturating_sub(t) <= DUC_STREAM_US)
    }

    fn ddc0_rate_ksps(&self) -> Option<u32> {
        self.session.as_ref().and_then(|s| s.s.ddc.as_ref()).map(|d| be16(d, 18) as u32)
    }

    /// The reason DDC0 does not run (0 = running), Table B8-3.
    /// Stream reason order of Table B8-3 (0042): 10, 9, 8 (radio-wide); 1 (not enabled by the
    /// host); 13, 6, 11, 12, 5 (General-packet refusals); 2, 14 (not offered, not calibrated);
    /// 3, 4, 7 (stream parameters).
    /// 0110 (proposed): LINK (8) comes before RUN_CLEAR (9) in Table B8-3's radio-wide order
    fn slow_link_first(&self) -> bool {
        self.link_mbit < 100
    }

    pub fn ddc0_reason(&self) -> u8 {
        if self.update_in_progress {
            return sr::UPDATE;
        }
        if self.slow_link_first() {
            return sr::LINK;
        }
        let Some(s) = self.session.as_ref() else { return sr::RUN_CLEAR };
        if self.link_mbit < 100 {
            return sr::LINK;
        }
        let enabled = s.s.ddc.as_ref().map_or(false, |d| d[7] & 1 != 0);
        if !enabled {
            return sr::NOT_ENABLED;
        }
        if let Some(g) = &s.s.general {
            let b37 = g.b(37);
            if b37 & 0b1000 == 0 {
                return sr::FREQ_ENCODING;
            }
            if b37 & 0b11 != 0 {
                return sr::TIMESTAMP;
            }
            if b37 & 0b100 != 0 {
                return sr::VNA;
            }
            if g.b(39) & !0b101 != 0 {
                return sr::FORMAT;
            }
        }
        // B6.1 (0042): DDC0 is not offered until the FPGA configuration frame is set (P-RX-2)
        if !self.has_param("P-RX-2") {
            return sr::NOT_OFFERED;
        }
        // 0142 (Table B8-3 order: 2, 14, then 15, then 3, 4, 7)
        if self.ddc0_paused {
            return sr::KEYED_PAUSE;
        }
        // 0148: 17 after 15, before 16
        if self.ddc0_short {
            return sr::AHEAD_SHORT;
        }
        // 0144: after 15, before 3, 4, 7 (a rate not offered is refused, not held: ddc0_setup_step)
        if self.ddc0_held {
            return sr::SETUP_WAIT;
        }
        let d = s.s.ddc.as_ref().unwrap();
        if !self.rate_offered(be16(d, 18)) {
            return sr::RATE;
        }
        if !(d[22] == 0 || d[22] == 24) {
            return sr::SIZE;
        }
        0
    }

    /// B10.6 Table B10-1: the DUC-specific packet in force refuses DUC I&Q and the key: byte 5 bit 0 (EER, 12), a
    /// rate other than 192 ksps (bytes 14-15, 3) or bits other than 24 (byte 16, 4; 0 read as 192 and 24). 0: none.
    pub fn duc_refusal(&self) -> u8 {
        let Some(d) = self.session.as_ref().and_then(|s| s.s.duc.as_ref()) else { return 0 };
        let rate = if d.len() > 15 { be16(d, 14) } else { 0 };
        let bits = if d.len() > 16 { d[16] } else { 0 };
        if d[5] & 1 != 0 {
            sr::EER
        } else if !(rate == 0 || rate == 192) {
            sr::RATE
        } else if !(bits == 0 || bits == 24) {
            sr::SIZE
        } else {
            0
        }
    }

    /// DUC0 byte of STREAM_STATUS: radio-wide, then EER (12), then 14, then rate (3) and bits (4) (Table B8-3's order,
    /// B10.6; T-B10-10).
    pub fn duc0_reason(&self) -> u8 {
        if self.update_in_progress {
            return sr::UPDATE;
        }
        if self.slow_link_first() {
            return sr::LINK;
        }
        if self.session.is_none() {
            return sr::RUN_CLEAR;
        }
        if self.link_mbit < 100 {
            return sr::LINK;
        }
        // T-B10-10 (spec 1e52198): the first in Table B8-3's order, so 12 (EER) before 3, and 2 or 14 before 3 and 4
        let r = self.duc_refusal();
        if r == sr::EER {
            return r;
        }
        if !self.tx_may_key() {
            return sr::TX_NOT_CALIBRATED;
        }
        r
    }
    fn rate_offered(&self, ksps: u16) -> bool {
        let bit = match ksps {
            48 => 0,
            96 => 1,
            192 => 2,
            384 => 3,
            _ => return false,
        };
        self.cfg.ddc_rates & (1 << bit) != 0
    }

    // ---------- arm / unkey / session end ----------
    fn unkey(&mut self, reason: u8, out: &mut Vec<Tx>) {
        let rf_was = self.hw.tx_levels;
        self.duc_fifo.clear(); // B10.7: emptied at every unkey, session end and takeover (0022 §32)
        self.hang_until = None;
        self.straight_delta = None;
        self.cw_off_at = None;
        if self.cw_hold.take().is_some() {
            let now = self.now;
            self.keyer.stop(now, &mut Vec::new());
        }
        if let Some(p) = self.rf.pending.take() {
            if p.source == SRC_ATU {
                self.atu.cycle = None;
                self.atu.last_end = Some(self.now);
                self.atu.state = 4;
            }
        }
        if self.tx.keyed && self.tx.source == SRC_CWX {
            let now = self.now;
            if rf_was {
                self.log_key(now, false);
            }
            if reason != unkey::CW_CAP && !self.keyer_ends {
                self.keyer.stop(now, &mut Vec::new());
            }
        }
        if self.ptt_cw {
            let now = self.now;
            self.keyer.stop(now, &mut Vec::new()); // the element ends with the transmission (B10.5b)
            self.ptt_cw = false;
            self.ptt_cw_ready = false;
            self.ptt_cw_block = false;
        }
        if self.tx.keyed && self.tx.source == SRC_ATU {
            // A3.9b items 6, 7 (0047): every end but a tuned one leaves ATU_STATE 4
            let tuned = reason == unkey::ATU_ENDED && self.atu.cycle.map_or(false, |c| c.2);
            if tuned {
                // the result stored for the TX frequency (A3.9b item 7); the ATU is at it
                let slot = self.atu_key(self.duc_hz());
                self.atu_mode = 1; // a tuned cycle leaves the ATU in line (0100)
                let id = self.atu.next_id;
                self.atu.next_id += 1;
                self.atu.memory.insert(slot, id);
                self.atu.current = id;
            }
            self.atu.cycle = None;
            self.atu.last_end = Some(self.now);
            self.atu.state = if tuned { 3 } else { 4 };
            let st = self.atu_state();
            self.push(&[(reg::ATU_STATE, st)], out);
        }
        if self.tx.keyed {
            if self.tx.source != SRC_CWX && rf_was {
                let now = self.now;
                self.log_key(now, false); // key.log: RF off (format v1.5); CWX logged above
            }
            if reason != unkey::LIMIT {
                self.tx.limit = 0;
            }
            self.tx.keyed = false;
            self.set_ddc0_pause(false, out); // 0142 item 1: DDC0 resumes, its numbers skipped by the packets not sent
            self.set_ddc0_short(false, out); // 0148: the reason 17 pause ends at the unkey, skipped as reason 15's
            self.tx.source = 0;
            self.tx.unkey = reason;
            self.last_unkey_at = Some(self.now);
            self.faults.swr_reduce = false;
            self.pa.clear();
            let now = self.now;
            self.rf.note(now, "key", 0);
            self.rf.unkey_at = Some(now); // A3.9a items 1, 4: RF off; SEND, T/R and relays wait for RF gone
            if rf_was {
                self.rf.note(now, "rf", 0);
            }
            self.hw.tx_levels = false;
            if let Some(s) = self.session.as_mut() {
                s.keyed_at = None;
            }
            let w = self.tx_state_word();
            self.push(&[(reg::TX_STATE, w)], out);
        }
    }
    /// The T/R lines (PF4 low, PF6, PC7, PH11 high) at TX in hw.observe: the T/R relay as commanded (rf.log "tr"),
    /// or RF_PATH_TEST's T/R state 1 (0125). Through the CW hang delay and until RF gone they stay at TX, also
    /// between elements with RF off (openg7250, 6 Dec 2026: the lines follow the relay, not RF-on).
    pub fn tr_lines_tx(&self) -> bool {
        self.rf.tr_tx || self.rf_test.map_or(false, |(_, t, _)| t == 1)
    }

    /// A key accepted under A3.1a that still waits for the RF path, or RF on (B11.6a "keys").
    pub fn keying(&self) -> bool {
        self.tx.keyed || self.rf.pending.is_some()
    }

    /// The request of a pending key still asserted (A3.9a item 3: "if the request is still asserted").
    /// The owner's CWX request as last received: bit [0] with a paddle bit, not ignored by B11.6a's 10 ms rule.
    fn cwx_req_held(&self) -> bool {
        self.session.as_ref().map_or(false, |s| s.s.hp.cwx_req && !s.s.hp.cwx_ignored)
    }

    fn request_held(&self, source: u8) -> bool {
        match source {
            1 => self.session.as_ref().map_or(false, |s| s.s.hp.ptt),
            SRC_CWX => self.keyer.keyed(),
            _ => self.atu.cycle.is_some(),
        }
    }

    /// The return to receive at `t` (A3.1b, A3.9a item 4): T/R back, the relay state of the receive frequency, the
    /// ATU's, and the deferred attenuators; at the unkey a write after SEND's release (spec 8686ac46).
    fn return_to_receive(&mut self, t: u64) {
        self.rf.tr(t, false);
        let rx = self.rx_state();
        self.rf.relays(t, rx);
        let f = self.ddc_hz();
        self.atu_follow(t, f);
        if let Some(v) = self.rx_att_pending.take() {
            self.rx_att = Some(v); // the deferred RX attenuator (spec ef61499)
            self.rf.note(t, "rx_att", v as u32);
        }
        if let Some(v) = self.fe_att_pending.take() {
            self.fe_att = v; // 0101: the deferred step attenuator
            self.rf.note(t, "fe_att", v as u32);
        }
    }

    /// The RF path every tick (A3.9a): RF gone after an unkey, then SEND released, T/R back and the deferred changes
    /// (the relay state of the receive frequency); a pending key: TX state, T/R, settle, SEND, RF delay, RF.
    pub fn rf_tick(&mut self, out: &mut Vec<Tx>) {
        use crate::rfpath::{P_RF_OFF_MW, T_RESET_WAIT_US, WRITE_GAP_US};
        let now = self.now;
        if self.rf.release_at.map_or(false, |r| now > r) {
            self.rf.release_at = None; // a release of an earlier tick: its later write is done
        }
        if let Some(u) = self.rf.unkey_at {
            let fwd = self.sensors.seen(false).fwd_mw;
            if now >= u + self.rf.t_rf_off() && fwd < P_RF_OFF_MW {
                self.rf.unkey_at = None;
                self.rf.set_send(now, false);
                self.rf.release_at = Some(now); // the relays in a later write (spec 8686ac46)
                if self.rf.pending.is_none() {
                    // the return to receive (A3.1b, A3.9a item 4), a write after SEND's release; a waiting edge goes
                    // straight to TX (item 3a)
                    self.return_to_receive(now + WRITE_GAP_US);
                }
            } else if now >= u + T_RESET_WAIT_US && self.tx_calibrated() {
                self.enter_fault(crate::safety::code::RF_NOT_KEYED, out); // A3.9a item 1a
            }
        }
        if self.rf.pending.is_none() && !self.tx.keyed && self.rf.unkey_at.is_none() && self.rf.release_at != Some(now)
            && (self.rf.tr_tx || self.rf.send || self.rf.state != self.rx_state())
        {
            // a key refused or released before it keyed (or before RF): no RF to wait for, back to the receive state;
            // SEND asserted is released first and the relays follow in a later write (spec 8686ac46)
            let t = if self.rf.send {
                self.rf.set_send(now, false);
                self.rf.release_at = Some(now);
                now + WRITE_GAP_US
            } else {
                now
            };
            self.rf.tr(t, false);
            let rx = self.rx_state();
            self.rf.relays(t, rx);
            let f = self.ddc_hz();
            self.atu_follow(t, f);
        }
        let Some(mut p) = self.rf.pending else { return };
        let keyable = match p.source {
            1 => self.ptt_keyable(),
            SRC_CWX => self.cwx_may_key(),
            _ => self.atu_keyable(),
        };
        if !self.request_held(p.source) || !keyable || self.rf.past_bound(&p, now) {
            // released, a condition of A3.1a no longer holds, or the bound reached: refused, not latched
            if self.rf.past_bound(&p, now) {
                self.logf("key refused: the RF path did not settle within t_rf_off + t_settle");
                // rf.log "key_refused" (model only): item 3's refusal itself, also where T/R never left RX (--relays
                // settle: the band relays still settling), so T-A3-76 tells a drop from a key that never came
                self.rf.note(now, "key_refused", 1);
            }
            self.rf.pending = None;
            if p.source == SRC_ATU {
                self.atu.cycle = None;
                self.atu.last_end = Some(now);
                self.atu.state = 4;
            }
            if self.cw_hold.take().is_some() {
                self.keyer.stop(now, &mut Vec::new());
            }
            let w = self.tx_state_word();
            self.push(&[(reg::TX_STATE, w)], out);
            return;
        }
        if self.rf.unkey_at.is_some() {
            return; // RF still going: no relay moves (item 1)
        }
        // SEND released in this tick: a waiting key's relays in a later write, WRITE_GAP_US after it (spec 8686ac46)
        let tw = if self.rf.release_at == Some(now) { now + WRITE_GAP_US } else { now };
        if p.key_at.is_none() {
            // the wait of item 3: the band relays to the TX state, settled while unkeyed. With --relays settle a
            // relay still moving (the return to receive) is not commanded again before it settles
            if self.rf.settle_first && self.rf.state != p.target && !self.rf.settled(now) {
                self.rf.pending = Some(p);
                return;
            }
            self.rf.relays(tw, p.target);
            if p.source != SRC_ATU {
                let f = self.duc_hz();
                self.atu_follow(tw, f); // the key recalls the stored state for the TX frequency, or bypass (A3.9b item 7)
            }
            if !self.rf.settled(now) {
                self.rf.pending = Some(p);
                return;
            }
            // B10.5a item 4 (spec 6775dca2): a CWX request keys at the end of item 3's wait only if the paddle request
            // is still asserted then; an iambic element whose paddle was released during the wait forms no element
            // (its request is no longer asserted), not latched. Once key-on has started item 4's sequence, the
            // element is sent whole (request_held: the keyer's element)
            if p.source == SRC_CWX && !self.cwx_req_held() {
                self.logf("key refused: the CWX request released during the wait (A3.9a item 3)");
                self.rf.pending = None;
                if self.cw_hold.take().is_some() {
                    self.keyer.stop(now, &mut Vec::new());
                }
                let w = self.tx_state_word();
                self.push(&[(reg::TX_STATE, w)], out);
                return;
            }
            if self.rf.release_at == Some(now) {
                // SEND released in this tick: the key (and SEND again) in a later one, not the release's own write
                self.rf.pending = Some(p);
                return;
            }
            // the key (A3.1a): T/R relay and RX attenuator to TX; TX_STATE bit 0 and the TX time from here (A3.4d)
            self.rf.tr(now, true);
            self.rf.note(now, "key", 1);
            p.key_at = Some(now);
            let d = self.duc_fifo.on_key(now); // B10.7: the first sample sent is at most 25 ms old when the key comes
            self.count_n("duc_fifo_drop", d);
            self.tx.keyed = true;
            self.fwd_reduce_held = false; // the next TX request ends the REDUCE held from the last (Table A3-2)
            self.tx.source = p.source;
            // B10.5b: a PTT key with CW selected and break-in clear (byte 5 as at the key; a change applies after the
            // unkey)
            let b5 = self.session.as_ref().and_then(|s| s.s.duc.as_ref()).map_or(0, |d| d.get(5).copied().unwrap_or(0));
            self.ptt_cw = p.source == 1 && b5 & 0x02 != 0 && b5 & 0x80 == 0;
            self.ptt_cw_ready = false;
            self.ptt_cw_block = false;
            // 0142 item 1: beside a DUC stream, the owner's DUC I&Q feeding the DUC (keyed by PTT, not CW selected)
            let beside = self.last_owner_duc.map_or(false, |t| now.saturating_sub(t) <= DUC_STREAM_US);
            self.set_ddc0_pause(beside, out);
            if let Some(s) = self.session.as_mut() {
                s.keyed_at = Some(now);
            }
            let w = self.tx_state_word();
            self.push(&[(reg::TX_STATE, w)], out);
        }
        // item 4: the T/R settle, SEND, the RF delay, RF
        if p.send_at.is_none() && self.rf.settled(now) {
            self.rf.set_send(now, true);
            p.send_at = Some(now);
        }
        self.rf.pending = Some(p);
        let delay = self.session.as_ref().and_then(|s| s.s.duc.as_ref()).map_or(0, |d| d.get(13).copied().unwrap_or(0));
        if p.send_at.map_or(false, |t| now >= t + delay as u64 * MS) {
            self.rf.pending = None;
            if let Some(h) = self.cw_hold.take() {
                let delta = now.saturating_sub(h);
                self.keyer.shift(delta); // the held element starts with RF, full length
                if self.keyer.straight() {
                    self.straight_delta = Some(delta);
                }
            }
            if p.source == 1 && self.ptt_cw {
                // B10.5b: no RF of the PTT transmission itself; elements form it from now on. A paddle bit already
                // raised (in the settle or the RF delay) and still held forms none until both bits are 0
                self.ptt_cw_ready = true;
                self.ptt_cw_block = self.session.as_ref().map_or(false, |s| s.s.hp.cwx_req);
                return;
            }
            if p.source == SRC_ATU {
                // the drive at the tune power before RF starts (A3.9b item 3): the lower of the profile's and L;
                // rf.log "tune_power" (mW) comes before "rf" 1, and the first ATU relay step after it
                let drive = self.session.as_ref().map_or(0, |s| s.s.hp.drive);
                let tune = crate::pa::ATU_TUNE_MW.min(self.limit_in_force(1) as f64);
                self.pa.reduce = crate::pa::Pa::scale_for(tune, drive);
                self.pa.cap = Some(tune);
                self.rf.note(now, "tune_power", tune as u32);
                self.atu.next_relay = Some((now + ATU_STEP_US, 1));
            }
            // 0085: at every key, before RF, the drive capped at the drive P-PWR-1 (the model's PA transfer) maps to L
            // for the band in use (the tune carrier has its own tune power, A3.9b item 3)
            self.drive_cap = if p.source != SRC_ATU {
                let l = self.l_band_mw();
                Some((255.0 * (l / crate::pa::P_FULL_MW).sqrt()).floor().min(255.0) as u8)
            } else {
                None
            };
            self.rf.note(now, "rf", 1);
            self.duc_fifo.rf_on(now); // the DUC takes its first sample from the FIFO's head (B10.7)
            self.last_nonzero_duc = None; // a new transmission: none of its DUC I&Q yet
            self.log_key(now, true); // key.log: RF enabled (the first mark is measured from it, B10.5a item 6)
            self.hw.tx_levels = true;
            self.hw.chain_a_bit7_ever = true;
            self.hw.bias_nonzero_ever = true;
        }
    }

    /// A3.1b, A3.9 at every High Priority packet: while keyed a DUC0 that needs another TX state unkeys (reason 6;
    /// outside the ranges reason 4 with LIMIT_TX_FREQ) before it applies; a waiting key whose TX state changes is
    /// refused; unkeyed and with nothing waiting the relays follow DDC0; a DDC0 change while keyed is deferred.
    fn rf_on_frequency(&mut self, duc_changed: bool, out: &mut Vec<Tx>) {
        let f = self.session.as_ref().map_or(0, |s| phase_to_hz(s.s.hp.duc0_phase).round() as u32);
        let tx_state = crate::rfpath::state_of(f, &cap::TX_BANDS);
        if self.tx.keyed && duc_changed && tx_state != 0 && !self.in_range(f) {
            // 0084: a band closed at 0 W is outside the ranges in force: unkey, reason 4, LIMIT_TX_FREQ
            self.tx.limit = limit::TX_FREQ;
            self.tx.outside = true;
            self.unkey(unkey::LIMIT, out);
        } else if self.tx.keyed && duc_changed && tx_state == self.rf.state && self.tx.source != SRC_ATU
            && self.atu_want(f) != self.atu.current
        {
            // A3.9 "ATU memory recall": a retune inside the TX state that would recall another ATU state unkeys first
            self.logf("retune: another stored ATU state: unkey before the recall");
            self.unkey(unkey::RF_PATH, out);
        } else if self.tx.keyed && duc_changed && tx_state != self.rf.state {
            if tx_state == 0 {
                self.tx.limit = limit::TX_FREQ;
                self.tx.outside = true;
                self.unkey(unkey::LIMIT, out);
            } else {
                self.unkey(unkey::RF_PATH, out);
            }
        } else if let Some(p) = self.rf.pending {
            if duc_changed && tx_state != p.target {
                self.rf.pending = None; // a further change of the TX state during the wait refuses (item 3)
                self.logf("key refused: the TX RF-path state changed during the wait");
                let w = self.tx_state_word();
                self.push(&[(reg::TX_STATE, w)], out);
            }
        } else if !self.tx.keyed && self.rf.unkey_at.is_none() && self.rf.release_at != Some(self.now) {
            let now = self.now;
            let rx = self.rx_state();
            self.rf.relays(now, rx); // unkeyed: the state of the receive frequency (A3.1b)
            let f = self.ddc_hz();
            self.atu_follow(now, f);
        }
    }

    /// DUC-specific byte 59 (spec ef61499): with P-RF-4 set, an RF-path field. Unkeyed it is stored at once (no
    /// relay moves: it is the attenuation during TX, in effect from the next key); while
    /// keyed it is deferred to the end of the transmission; a change in a CW gap (the hang delay, RF off) ends the
    /// hang delay with unkey reason 6 and applies after RF gone. A value equal to the one in force or deferred is no
    /// change. rf.log "rx_att" when it applies. Alex words and the step attenuators of Table B7-2 stay ignored.
    /// 0101: High Priority byte 1443 (requested dB) to the nearest attenuator step, the higher one on a tie. Unkeyed
    /// it applies at once; keyed it is deferred to the return to receive; in a CW gap it ends the hang delay
    /// (reason 6). A request that maps to the step in force or deferred is no change. rf.log "fe_att" (dB).
    fn fe_att_request(&mut self, req: u8, out: &mut Vec<Tx>) {
        let step = *FE_STEPS_DB.iter().min_by_key(|s| ((**s as i32 - req as i32).abs(), u8::MAX - **s)).unwrap();
        if self.fe_att_pending.unwrap_or(self.fe_att) == step {
            return;
        }
        let now = self.now;
        if !self.tx.keyed && self.rf.unkey_at.is_none() && self.rf.release_at != Some(self.now) {
            self.fe_att = step;
            self.fe_att_pending = None;
            self.rf.last_cmd = now;
            self.rf.note(now, "fe_att", step as u32);
        } else if self.tx.keyed && self.tx.source == SRC_CWX && !self.hw.tx_levels {
            self.fe_att_pending = Some(step);
            self.logf("the step attenuator changed in a CW gap: the hang delay ends (A3.4d)");
            self.unkey(unkey::RF_PATH, out);
        } else {
            self.fe_att_pending = Some(step);
        }
        let st = self.fe_att as u32 | (self.preamp as u32) << 8;
        self.push(&[(reg::FRONTEND_STATE, st)], out);
    }

    fn rx_att_write(&mut self, v: u8, out: &mut Vec<Tx>) {
        if !self.holds("P-RF-4") {
            return;
        }
        let target = self.rx_att_pending.or(self.rx_att);
        if target == Some(v) {
            return;
        }
        let now = self.now;
        if !self.tx.keyed && self.rf.unkey_at.is_none() && self.rf.release_at != Some(self.now) {
            // unkeyed nothing switches: the attenuation during TX takes effect with the next key
            self.rx_att = Some(v);
            self.rx_att_pending = None;
            self.rf.note(now, "rx_att", v as u32);
        } else if self.tx.keyed && self.tx.source == SRC_CWX && !self.hw.tx_levels {
            self.rx_att_pending = Some(v);
            self.logf("RX attenuator change in a CW gap: the hang delay ends (A3.4d)");
            self.unkey(unkey::RF_PATH, out);
        } else {
            self.rx_att_pending = Some(v); // keyed, or RF still going after the unkey: at the return
        }
    }

    /// A3.1a: the TX frequency inside a transmit range in force. With 0084, a tx_band entry whose C-3 power limit
    /// is 0 W is none (0 W closes a band).
    fn in_range(&self, f: u32) -> bool {
        cap::TX_BANDS.iter().enumerate().any(|(i, (lo, hi))| {
            f >= *lo && f <= *hi
                && (self.meas_50(i) || !(self.mgmt.as_ref().map_or(false, |m| m.conf.band_limits.get(i) == Some(&0))))
        })
    }

    /// An owner's write of an RF-path relay (A3.9; 0099, 0100): KEYED while keyed, except in a gap between CW
    /// elements, where it ends the hang delay (unkey reason 6) and then applies. None: it may apply now.
    fn rf_path_write_keyed(&mut self, out: &mut Vec<Tx>) -> Option<u8> {
        if !self.tx.keyed && self.rf.pending.is_none() {
            return None;
        }
        if self.tx.keyed && self.tx.source == SRC_CWX && !self.hw.tx_levels {
            self.logf("an RF-path write in a CW gap: the hang delay ends (A3.4d)");
            self.unkey(unkey::RF_PATH, out);
            return None;
        }
        Some(wr::KEYED)
    }

    /// L for the band in use (A3.4c): the forward-power limit in force and the band's C-3 limit, the lower.
    pub fn l_band_mw(&self) -> f64 {
        // limit_in_force(1) is already the band's own (0118 point 3): built-in, C-3 and session, the strictest
        let l = self.limit_in_force(1) as f64;
        let l = self.fwd_band().filter(|b| !self.meas_50(*b)).and_then(|b| self.band_c3_mw(b)).map_or(l, |c| l.min(c as f64));
        self.meas_cap_band_mw().map_or(l, |c| l.min(c)) // 0105
    }

    /// The 0-based tx_band entry of DUC0's frequency, if it lies in one.
    fn fwd_band(&self) -> Option<usize> {
        let b = crate::rfpath::state_of(self.duc_hz(), &cap::TX_BANDS) as usize;
        (b >= 1).then(|| b - 1)
    }

    /// A band's persistent power limit (C-3, GET_CONFIG tag 8, in 0.1 W) in mW, at most the built-in value.
    fn band_c3_mw(&self, b: usize) -> Option<u32> {
        let w = self.mgmt.as_ref().and_then(|m| m.conf.band_limits.get(b).copied())?;
        Some((w as u32 * 100).min(self.persistent_limits[1]))
    }

    /// 0118 point 1: the loosest persistent power limit of any band (each at most its built-in value); the built-in
    /// value where no C-3 is known.
    fn fwd_loosest_mw(&self) -> u32 {
        (0..cap::TX_BANDS.len()).filter_map(|b| self.band_c3_mw(b)).max().unwrap_or(self.persistent_limits[1])
    }

    fn duc_hz(&self) -> u32 {
        self.session.as_ref().map_or(0, |s| phase_to_hz(s.s.hp.duc0_phase).round() as u32)
    }

    /// The receive frequency the RF path follows (A3.1b). Between a session end and the next session the RX-side
    /// settings carried for a restart by the same host stay in force (B5.4; 0022 §78; A3.6: at a stop, a watchdog
    /// standby, a link loss or a takeover only the TX-side part of the safe state applies), so the band relays keep
    /// the receive state of that DDC0. The RX-side part applies only when another host starts (B5.2) or at a reset.
    fn ddc_hz(&self) -> u32 {
        match self.session.as_ref() {
            Some(s) => phase_to_hz(s.s.hp.ddc0_phase).round() as u32,
            None => self.carried.as_ref().map_or(0, |c| phase_to_hz(c.hp.ddc0_phase).round() as u32),
        }
    }

    /// The ATU state a frequency recalls: its slot's stored state, else bypass (0); without P-ATU-1 the ATU stays
    /// as it is (bypassed, its latches unwritten).
    fn atu_want(&self, f: u32) -> u32 {
        if !self.holds("P-ATU-1") {
            return self.atu.current;
        }
        if self.atu_mode == 0 {
            return 0; // ATU_MODE 0: bypassed whatever is stored
        }
        self.atu.memory.get(&self.atu_key(f)).copied().unwrap_or(0)
    }

    /// The ATU memory's key: the frequency slot (placeholder), or with 0103 the tx_band entry and the antenna.
    fn atu_key(&self, f: u32) -> u32 {
        let band = crate::rfpath::state_of(f, &cap::TX_BANDS) as u32;
        1_000_000 + band * 10 + self.antenna as u32
    }

    /// Recall the ATU state for `f` where it differs: an RF-path change (A3.9), settled as a relay (rf.log
    /// "atu_recall", the state; 0 bypass). Never while keyed: the callers are the key's wait and the unkeyed path.
    fn atu_follow(&mut self, now: u64, f: u32) {
        let want = self.atu_want(f);
        if want != self.atu.current {
            self.atu.current = want;
            self.rf.last_cmd = now;
            self.rf.note(now, "atu_recall", want);
        }
    }

    /// The relay state of the receive frequency (DDC0; A3.1b while unkeyed).
    fn rx_state(&self) -> u16 {
        let f = self.ddc_hz();
        crate::rfpath::state_of(f, &cap::TX_BANDS)
    }

    /// The conditions of A3.1a for the PTT at the end of the wait, as try_key checks them at the edge.
    fn ptt_keyable(&self) -> bool {
        let Some(s) = self.session.as_ref() else { return false };
        let freq = phase_to_hz(s.s.hp.duc0_phase).round() as u32;
        let inside = self.in_range(freq);
        let pa = s.s.general.as_ref().map_or(false, |g| g.pa_enable());
        self.tx_may_key() && self.arm.state == 1 && inside && pa && self.mode_class != 0 && !self.update_in_progress
    }

    fn reducing(&self) -> bool {
        self.faults.swr_reduce
            || self.faults.temp_reduce
            || self.pa.reduce < 1.0
            || self.fwd_reduce_held
            || (self.tx.keyed && self.sensors.supply_mv < crate::safety::sim::SUPPLY_LO_MV)
    }
    fn fault_pairs(&self) -> Vec<(u16, u32)> {
        [reg::SAFETY_STATE, reg::FAULT_CODE, reg::FAULT_FLAGS, reg::FAULT_CLASS, reg::TRIP_COUNT]
            .iter()
            .map(|&a| (a, self.read(a).unwrap_or(0)))
            .collect()
    }
    /// A3.5 "Entry": unkey, drop the arm (FAULT), refuse arms; RX continues. Logged and counted (fault_<code>).
    /// 0125: the test state of RF_PATH_TEST ends; every output of Table A3-6b back at its safe level (PB14 last).
    pub fn rf_test_end(&mut self, why: &str) {
        self.rf_test_latches = None;
        if let Some((f, t, _)) = self.rf_test.take() {
            self.logf(&format!("rf-path test ended ({why}): frame 0x{f:02x} tr {t}; outputs at their safe levels"));
        }
    }

    pub fn enter_fault(&mut self, c: u8, out: &mut Vec<Tx>) {
        self.rf_test_end("fault entry");
        let now = self.now;
        if !self.faults.enter(c, now) {
            return;
        }
        self.meas_clear("fault entry"); // 0105
        self.count(&format!("fault_{c}"));
        self.rf.note(now, "fault", c as u32);
        if let Some(id) = crate::safety::limit_of(c) {
            // a limit trip with action FAULT is a trip "UNKEY or stronger" (Table B8-2 TRIP_COUNT, LIMIT_STATUS)
            self.faults.trip_count = self.faults.trip_count.saturating_add(1);
            self.count("trip_count");
            self.faults.status |= 1 << (16 + id);
        }
        self.logf(&format!("fault {c} (class {})", self.faults.class()));
        if self.armed() {
            self.drop_arm(drop::FAULT, out);
        } else {
            self.unkey(unkey::ARM_DROPPED, out);
        }
        let p = self.fault_pairs();
        self.push(&p, out);
    }
    /// A limit trip with action UNKEY: unkey (arm kept), TRIP_COUNT, LIMIT_STATUS tripped bit.
    fn trip(&mut self, id: u8, out: &mut Vec<Tx>) {
        if !self.tx.keyed {
            return;
        }
        self.tx.limit = id;
        self.unkey(unkey::LIMIT, out);
        self.faults.trip_count = self.faults.trip_count.saturating_add(1);
        self.count("trip_count");
        self.faults.status |= 1 << (16 + id);
        let p = self.fault_pairs();
        self.push(&p, out);
    }
    /// Table A3-2 sensor plausibility on raw words against the build's P-SEN-2 (0137), for the sensors it lists
    /// (bits of SENSORS returned): missing, no word read for longer than the detection time; out of range, a word
    /// below low or above high at a read; stuck, the same word at every read for longer than the detection time,
    /// where the value is expected to change: forward and reflected power while RF is commanded, temperature and
    /// supply always (over the detection time). Sets plaus_fault. Each tick is a read.
    fn plausibility(&mut self, sens: &crate::safety::Sensors) -> u32 {
        use crate::safety::SIM_CONV;
        let v = self.cfg.sen2.clone().or_else(|| crate::encodings::simulated("P-SEN-2")).unwrap_or_default();
        let list = crate::encodings::sen2(&v);
        let words = self.raw_words();
        let (now, rf) = (self.now, self.hw.tx_levels);
        let mut listed = 0u32;
        // 282ebbfa: every sensor P-SEN-2 lists is judged, of any kind and index; one the model does not read (not in
        // SIM_CONV at index 0, nor a PA temperature 1-3: supply current 4, exciter 6) has no word at all, so it is
        // missing once its detection time has passed since the first judged read
        let since = *self.plaus_unread_since.get_or_insert(now);
        let second = |e: &crate::encodings::Sen2| e.kind == 2 && (1..=3).contains(&e.index);
        for e in list.iter().filter(|e| (e.index != 0 || !SIM_CONV.iter().any(|c| c.1 == e.kind)) && !second(e)) {
            if now.saturating_sub(since) > e.detect_ms as u64 * MS {
                self.plaus_fault = true;
            }
        }
        // T-A3-84 (e): the model's second reader reads PA temperature sensors 1-3 (kind 2, index 1-3) with sensor 0's
        // word; it does not fail, so they are judged on their range only. The second reader is a model construct,
        // not the board's layout (a real second reader would come through the HIS and the gate)
        let w2 = crate::safety::raw_of("pa_temp_mc", sens.pa_temp_mc as i64);
        for e in list.iter().filter(|e| second(e)) {
            if w2 < e.low || w2 > e.high {
                self.plaus_fault = true;
            }
        }
        for (i, c) in SIM_CONV.iter().enumerate() {
            let Some(e) = list.iter().find(|e| e.kind == c.1 && e.index == 0) else {
                self.plaus[i] = None;
                continue;
            };
            listed |= 1 << i;
            let detect = e.detect_ms as u64 * MS;
            let changes = match c.1 { 0 | 1 => rf, _ => true };
            if sens.reader_failed {
                self.plaus_fault = true; // spec 32b32083: a failed reader detected as such is detection at once
                continue;
            }
            if sens.missing >> i & 1 != 0 {
                let last = self.plaus[i].map(|p| p.2).unwrap_or(now);
                self.plaus[i] = Some(self.plaus[i].map_or((0, now, last), |p| (p.0, p.1, last)));
                if now.saturating_sub(last) > detect {
                    self.plaus_fault = true;
                }
                continue;
            }
            let w = words[i];
            if w < e.low || w > e.high {
                self.plaus_fault = true;
            }
            let since = match self.plaus[i] {
                Some((last_w, since, _)) if last_w == w && changes => since,
                _ => now,
            };
            self.plaus[i] = Some((w, since, now));
            if changes && now.saturating_sub(since) > detect {
                self.plaus_fault = true;
            }
        }
        listed
    }
    /// The sensor limits of Table A3-2 and the faults of A3.5, every tick, only while TX is enabled (P-SEN-2's
    /// placeholder). Values: safety::sim (simulated, placeholders).
    fn safety_tick(&mut self, out: &mut Vec<Tx>) {
        use crate::safety::{code, sim};
        if !self.tx_may_key() {
            self.plaus = [None; 5]; // not judged: stuck and missing counted from the first judged read
            self.plaus_unread_since = None;
            return;
        }
        let now = self.now;
        let (inhibit0, status0) = (self.faults.inhibit, self.faults.status);
        let sens = self.sensors.seen(self.hw.tx_levels); // a while_keyed sensor follows RF enabled
        // 282ebbfa: a sensor P-SEN-2 does not list has no range and is not judged (missing or not)
        let _listed = self.plausibility(&sens);
        // An input that cannot be read (above Table A3-2; spec 074bdf0a, 604f2bc3): while keyed, UNKEY with the one
        // limit id (LIMIT_SENSOR for a failed reader, else the row's own), LIMIT_STATUS bit 16 + n for every row n
        // it makes unreadable; the next key refused while it stays unreadable (try_key), armed or keyed. Before the
        // plausibility row's SENSOR_IMPLAUSIBLE in the same tick: the model unkeys by the trip first
        if let Some((id, rows)) = crate::safety::unreadable(&sens) {
            if self.tx.keyed {
                self.faults.status |= rows << 16;
                self.trip(id, out);
            }
        }
        if self.plaus_fault {
            self.plaus_fault = false;
            self.enter_fault(code::SENSOR_IMPLAUSIBLE, out); // 0137: before the T4 check
        }
        // "RF while not keyed" judges RF commanded (Table A3-2; A3.9a item 6): an element on with its ramps, so the
        // check also runs in the gaps between CW elements and in the hang delay; inside a PTT transmission with
        // DUC I&Q, up to the last non-zero sample (a PTT transmission with no DUC I&Q at all counts as commanded)
        let (commanded, since) = if self.hw.tx_levels {
            match (self.tx.source, self.last_nonzero_duc) {
                (1, Some(t)) => (now < t + sim::T_BLANK_US, Some(t)),
                _ => (true, None),
            }
        } else {
            (false, self.last_unkey_at)
        };
        if !commanded && sens.missing & 1 == 0 && sens.fwd_mw > sim::RF_NOT_KEYED_MW
            && since.map_or(true, |t| now >= t + sim::T_BLANK_US)
        {
            self.enter_fault(code::RF_NOT_KEYED, out);
        }
        // PA temperature: T1 WARN, T2 REDUCE, T3 UNKEY with inhibit (T3 in force: LIMIT_PA_TEMP may tighten it), T4 FAULT
        let t3 = self.limit_in_force(3) as i32; // built-in, persistent, session (A3.4 rule 1)
        // 0138 (a): a T3 in force at or below T2 or T1 lowers them in force (T2 the lower of T2 and T3, T1 the lower
        // of T1 and that T2; T4 unchanged; nothing stored): the rows keep their order, at equal values all act
        let t2 = sim::T2_MC.min(t3);
        let t1 = sim::T1_MC.min(t2);
        let t = sens.pa_temp_mc;
        let lid = |n: u8| 1u32 << n;
        if t >= sim::T4_MC {
            self.enter_fault(code::PA_OVERTEMP, out);
        }
        if std::mem::take(&mut self.first_reading_due) && t >= t3 - sim::HYST_MC {
            self.faults.inhibit |= lid(limit::PA_TEMP); // 0107 (a): at a start, from the first reading
        }
        if t >= t2 {
            self.faults.temp_reduce = true;
        } else if t < t2 - sim::HYST_MC {
            self.faults.temp_reduce = false;
        }
        if t >= t1 || self.faults.temp_reduce {
            self.faults.status |= lid(limit::PA_TEMP);
        } else if t < t1 - sim::HYST_MC && !self.faults.temp_reduce {
            self.faults.status &= !lid(limit::PA_TEMP);
        }
        // T3 after T2 and T1: at equal values the REDUCE and WARN are in place when the unkey is pushed (0138)
        if t >= t3 {
            self.faults.inhibit |= lid(limit::PA_TEMP);
            self.trip(limit::PA_TEMP, out);
        } else if t < t3 - sim::HYST_MC {
            self.faults.inhibit &= !lid(limit::PA_TEMP);
        }
        // SWR, while keyed and above P_min: above S1 REDUCE (held to the end of the transmission), above S2 UNKEY;
        // 3 UNKEY trips within 10 s: FAULT SWR_REPEATED
        if self.tx.keyed {
            if let Some(swr) = sens.swr_x1000() {
                let s2 = self.limit_in_force(2);
                let s1 = sim::S1_X1000.min(s2);
                if swr > s2 {
                    self.trip(limit::SWR, out);
                    self.faults.swr_trips.retain(|&x| now < x + sim::SWR_WINDOW_US);
                    self.faults.swr_trips.push(now);
                    if self.faults.swr_trips.len() >= 3 {
                        self.faults.swr_trips.clear();
                        self.enter_fault(code::SWR_REPEATED, out);
                    }
                } else if swr > s1 {
                    self.faults.swr_reduce = true;
                    self.faults.status |= lid(limit::SWR);
                }
            }
        }
        if !self.faults.swr_reduce {
            self.faults.status &= !lid(limit::SWR);
        }
        // supply: over-voltage or below the lower value UNKEY with inhibit; under-voltage while keyed REDUCE; each
        // inhibit lifts after 2 s inside the range
        let mv = sens.supply_mv;
        // below the lower value: UNKEY with inhibit while keyed (Table A3-2 today); while unkeyed only with
        // proposed 0091 (a)
        let low = mv < sim::SUPPLY_UNKEY_MV; // 0091 (a): keyed or not
        if mv > sim::SUPPLY_HI_MV || low {
            self.faults.inhibit |= lid(limit::SUPPLY_VOLTAGE);
            self.faults.supply_in_since = None;
            self.trip(limit::SUPPLY_VOLTAGE, out);
        } else if mv >= sim::SUPPLY_LO_MV {
            let since = *self.faults.supply_in_since.get_or_insert(now);
            if now >= since + sim::SUPPLY_OK_US {
                self.faults.inhibit &= !lid(limit::SUPPLY_VOLTAGE);
            }
        } else {
            self.faults.supply_in_since = None;
        }
        if self.tx.keyed && mv < sim::SUPPLY_LO_MV {
            self.faults.status |= lid(limit::SUPPLY_VOLTAGE);
        } else {
            self.faults.status &= !lid(limit::SUPPLY_VOLTAGE);
        }
        if sens.current_ma > sim::CURRENT_MAX_MA {
            self.trip(limit::CURRENT, out);
        }
        // forward power (A3.4c, Table A3-3): the keyer and the tune carrier have a constant envelope
        if self.tx.keyed {
            let drive = self.session.as_ref().map_or(0, |s| s.s.hp.drive);
            if self.hw.tx_levels && (self.tx.source == SRC_CWX || self.tx.source == SRC_ATU || (self.tx.source == 1 && self.ptt_cw)) {
                let drive = self.meas_drive(self.drive_cap.map_or(drive, |c| drive.min(c))); // 0085, 0105
                self.last_drive = drive;
                self.pa.push(now, 1.0, drive);
            }
            let l = self.limit_in_force(1) as f64;
            // the fold-back caps (A3.4a) and the tune power of a tune cycle (A3.9b item 3; A3.4 rule 5)
            let mut cap: Option<f64> = None;
            let mut lower = |c: f64| cap = Some(cap.map_or(c, |x: f64| x.min(c)));
            if self.faults.swr_reduce {
                lower(crate::pa::P_SWR_MW);
            }
            if self.faults.temp_reduce {
                lower(crate::pa::P_TEMP_MW);
            }
            if self.tx.source == SRC_ATU {
                lower(crate::pa::ATU_TUNE_MW.min(l));
            }
            // 0105: the measurement cap acts as a C-3 power limit (A3.4c)
            if let Some(c) = self.meas_cap_band_mw() {
                lower(c);
            }
            // every 5 ms: within the 10 ms of Table A3-2 for REDUCE, and a window scan of ~19 200 samples stays cheap
            if self.pa.due(now, 5 * MS) && self.pa.evaluate(now, l, self.mode_class, cap) {
                self.faults.status |= lid(limit::FWD_POWER);
            } else if self.pa.reduce >= 1.0 && !self.fwd_reduce_held {
                self.faults.status &= !lid(limit::FWD_POWER);
            }
            // a coupler reading injected while keyed (sensor.set fwd_power_mw, while_keyed) is the forward power the
            // safety core judges, where the model's PA would otherwise always meet the bound after its REDUCE: above L
            // REDUCE; still over 200 ms after the REDUCE started (no 100 ms window back inside meanwhile) UNKEY, 200 to
            // 210 ms after it (Table A3-2, spec 6c5f83f1)
            if self.sensors.while_keyed & 1 != 0 && self.sensors.missing & 1 == 0 && self.hw.tx_levels {
                if sens.fwd_mw as f64 > l {
                    self.fwd_inside_since = None;
                    self.fwd_reduce_since.get_or_insert(now);
                    self.fwd_reduce_held = true;
                    self.faults.status |= lid(limit::FWD_POWER);
                } else if self.fwd_reduce_since.is_some() {
                    let back = *self.fwd_inside_since.get_or_insert(now);
                    if now >= back + 100 * MS {
                        self.fwd_reduce_since = None;
                        self.fwd_inside_since = None;
                    }
                }
                if self.fwd_reduce_since.map_or(false, |t| now >= t + 200 * MS) {
                    self.fwd_reduce_since = None;
                    self.fwd_inside_since = None;
                    self.tx.limit = limit::FWD_POWER;
                    self.unkey(unkey::LIMIT, out);
                }
            }
        } else {
            self.fwd_reduce_since = None;
            self.fwd_inside_since = None;
        }
        // TX_ARM_STATE 1 <-> 2 with the inhibit (Table B8-2)
        if self.arm.state == 1 && self.faults.inhibit != 0 {
            self.unkey(unkey::LIMIT, out);
            self.arm.state = 2;
            let w = self.arm.word();
            self.push(&[(reg::TX_ARM_STATE, w)], out);
        } else if self.arm.state == 2 && self.faults.inhibit == 0 {
            self.arm.state = 1;
            let w = self.arm.word();
            self.push(&[(reg::TX_ARM_STATE, w)], out);
        }
        let reducing = self.reducing();
        if reducing != self.reduce_logged {
            self.reduce_logged = reducing;
            self.rf.note(now, "reduce", reducing as u32); // rf.log: REDUCE on or off (Table A3-2 reaction times)
        }
        if self.faults.status != status0 {
            let st = self.faults.status;
            self.rf.note(now, "status", st);
        }
        if self.faults.inhibit != inhibit0 || self.faults.status != status0 {
            let w = self.tx_state_word();
            let (i, st) = (self.faults.inhibit, self.faults.status);
            self.push(&[(reg::LIMIT_INHIBIT, i), (reg::LIMIT_STATUS, st), (reg::TX_STATE, w)], out);
        }
    }

    /// A3.2: unkey, disarm, new token, push. While not armed nothing changes (exceptions of A3.2).
    pub fn drop_arm(&mut self, reason: u8, out: &mut Vec<Tx>) {
        if !self.armed() {
            return;
        }
        self.unkey(unkey::ARM_DROPPED, out);
        self.arm.state = 0;
        self.arm.drop = reason;
        self.new_token();
        let (w, t) = (self.arm.word(), self.token);
        self.push(&[(reg::TX_ARM_STATE, w), (reg::TX_ARM_TOKEN, t)], out);
        self.logf(&format!("arm dropped, reason {reason}"));
    }
    fn reset_tx_settings(&mut self) {
        self.mode_class = 0;
        self.keyed_timeout_ms = 500;
        self.session_limits = [0; 4];
        if let Some(s) = self.session.as_mut() {
            s.s.duc = None;
            s.s.wd_general_seen = false;
            s.s.general_seen = false;
            if let Some(g) = s.s.general.as_mut() {
                g.raw[58] &= !1;
            }
        }
    }
    /// End of a session by stop, watchdog or link loss (RX settings carried for the same host).
    /// A1.6, A1.9 (0022 §73 item 1): an address change ends the P2 session: unkey, the arm dropped with
    /// SESSION_CHANGED, before the SET_CONFIG reply.
    pub fn end_session_address_change(&mut self, out: &mut Vec<Tx>) {
        if self.session.is_some() {
            self.end_session(drop::SESSION_CHANGED, false, out);
        }
    }

    fn end_session(&mut self, reason: u8, keep_counters: bool, out: &mut Vec<Tx>) {
        self.arm_due = None; // an arm accepted but not yet confirmed ends with its session
        self.meas_clear("session end"); // 0105
        let was_armed = self.armed();
        self.drop_arm(reason, out);
        if !was_armed {
            self.unkey(unkey::ARM_DROPPED, out);
        }
        self.duc_fifo.clear();
        if let Some(s) = self.session.take() {
            self.last_owner = Some(s.owner);
            let mut carry = s.s.clone();
            carry.duc = None;
            carry.wd_general_seen = false;
            carry.general_seen = false;
            if let Some(g) = carry.general.as_mut() {
                g.raw[38] &= !1; // byte 38 bit 0 not carried (B5.4 item 2)
                g.raw[58] &= !1;
            }
            self.carried = Some(carry);
            if !was_armed {
                self.new_token(); // A3.2 exception 3: a new token at every session end
            }
        }
        self.mode_class = 0;
        self.keyed_timeout_ms = 500;
        self.session_limits = [0; 4];
        self.keyer.reset();
        self.counters_continue = keep_counters;
        if !keep_counters {
            self.seq.clear();
        }
        self.setup.clear();
    }

    // ---------- inputs ----------
    pub fn on_datagram(&mut self, now: u64, rx: &Rx) -> Vec<Tx> {
        self.now = now;
        let mut out = Vec::new();
        // A1.8a item 3: another image or none; in the installer discovery and the P2 ports are closed
        if self.app != App::Own || (self.mgmt().inst.is_some() && rx.local_port != port::MGMT) {
            return out;
        }
        self.run_keyer(now, &mut out);
        let ip = *rx.src.ip();
        match rx.local_port {
            port::MGMT => {
                // a limit that is due acts before a request is handled, whenever it was received (B2.3, 0073)
                self.confirm_trial();
                let mut m = self.mgmt.take().expect("management state");
                m.tick(self, &mut out);
                m.on_request(self, rx, &mut out);
                self.put_mgmt(m);
                return out;
            }
            port::DISCOVERY => self.on_1024(rx, &mut out),
            _ => {
                if rx.local_port == port::HIGH_PRIORITY {
                    // 0058: every High Priority packet read from port 1027, from any source,
                    // before the subnet and owner checks
                    self.count("hp_rx");
                }
                if !self.own_subnet(ip) {
                    self.discard(rx.local_port, "outside-subnet");
                    return out;
                }
                match rx.local_port {
                    port::DDC_SPECIFIC => self.on_cc(rx, CcKind::Ddc, &mut out),
                    port::DUC_SPECIFIC => self.on_cc(rx, CcKind::Duc, &mut out),
                    port::HIGH_PRIORITY => self.on_cc(rx, CcKind::Hp, &mut out),
                    port::DUC_IQ => self.on_duc_iq(rx, &mut out),
                    port::REGMAP => self.on_regmap(rx, &mut out),
                    _ => {} // 1035: not a receiving port (Table B2-1)
                }
            }
        }
        out
    }

    fn on_1024(&mut self, rx: &Rx, out: &mut Vec<Tx>) {
        let d = rx.data;
        if d.len() < 5 {
            self.discard(port::DISCOVERY, "short");
            return;
        }
        match d[4] {
            0x02 => {
                if rx.src.port() == port::DISCOVERY {
                    self.count("disc_src1024");
                    self.discard(port::DISCOVERY, "from-port-1024");
                    return;
                }
                if !self.lim_disc.allow(&rx.src, self.now) {
                    self.count("disc_rate_drop");
                    self.discard(port::DISCOVERY, "rate");
                    return;
                }
                if let Some(s) = &self.session {
                    if s.owner == rx.src && self.armed() {
                        self.drop_arm(drop::REDISCOVERY, out);
                    }
                }
                let reply = self.discovery_reply(rx.src);
                out.push(Tx { src_port: port::DISCOVERY, dst: rx.src, data: reply });
            }
            0x03 => self.on_set_ip(rx, out),
            0x00 => {
                if !self.own_subnet(*rx.src.ip()) {
                    self.discard(port::DISCOVERY, "outside-subnet");
                    return;
                }
                self.on_cc(rx, CcKind::General, out)
            }
            0x04 | 0x05 => self.discard(port::DISCOVERY, "erase-program"),
            _ => self.discard(port::DISCOVERY, "unknown-command"),
        }
    }

    pub fn discovery_reply(&self, from: Host) -> Vec<u8> {
        let mut r = vec![0u8; 60];
        let running_other = self.session.as_ref().map_or(false, |s| s.owner != from);
        r[4] = if running_other { 0x03 } else { 0x02 };
        r[5..11].copy_from_slice(&self.cfg.mac);
        r[11] = BOARD_TYPE;
        r[12] = P2_VERSION;
        let (maj, min, _) = self.cfg.fw;
        r[13] = (maj as u32 * 10 + min as u32).min(255) as u8;
        r[20] = 1;
        r[21] = 1;
        r[22] = 0;
        r[23] = self.cfg.beta as u8;
        r
    }

    fn on_set_ip(&mut self, rx: &Rx, out: &mut Vec<Tx>) {
        let d = rx.data;
        if d.len() < 15 {
            self.discard(port::DISCOVERY, "short");
            return;
        }
        if d[5..11] != self.cfg.mac {
            self.discard(port::DISCOVERY, "other-mac");
            return;
        }
        let limited = rx.to_ip == Some(Ipv4Addr::BROADCAST);
        if !limited && !self.own_subnet(*rx.src.ip()) {
            self.count("setip_ignored");
            self.discard(port::DISCOVERY, "setip-outside-subnet");
            return;
        }
        let new_ip = Ipv4Addr::new(d[11], d[12], d[13], d[14]);
        self.logf(&format!("Set IP {new_ip} from {}", rx.src));
        // The model answers with a discovery reply and records the address; applying it to the
        // sockets is the shell's job (it restarts on the new address when asked). B3.9: the rate
        // limit of B3.2 and B11.14 limits that reply as any discovery reply, but is no precondition:
        // above it the Set IP is still applied and only its reply is dropped (and counted).
        if self.lim_disc.allow(&rx.src, self.now) {
            let reply = self.discovery_reply(rx.src);
            out.push(Tx { src_port: port::DISCOVERY, dst: rx.src, data: reply });
        } else {
            self.count("disc_rate_drop");
        }
        // the new address with the netmask of B3.9 (0039); 0.0.0.0 selects DHCP (the start values here)
        let new = if new_ip == Ipv4Addr::UNSPECIFIED {
            (self.cfg.ip, self.cfg.netmask)
        } else if in_subnet(new_ip, self.addr.0, self.addr.1) {
            (new_ip, self.addr.1)
        } else {
            (new_ip, Ipv4Addr::new(255, 255, 255, 0))
        };
        let mut m = self.mgmt.take().expect("management state");
        m.set_address(self, new);
        m.setip_store(self, new); // 0121: applied at once; the store write at most once per 60 s
        self.put_mgmt(m);
    }

    fn on_cc(&mut self, rx: &Rx, kind: CcKind, out: &mut Vec<Tx>) {
        let d = rx.data;
        let min = match kind {
            CcKind::General => 60,
            CcKind::Ddc => 1444,
            CcKind::Duc => 60,
            CcKind::Hp => 1444,
        };
        if d.len() < min {
            self.discard(rx.local_port, "short");
            return;
        }
        let d = &d[..min];
        if self.link_mbit < 100 && kind == CcKind::Hp && d[4] & 1 != 0 {
            if self.link_answer_allowed(rx.src) {
                let data = self.reg_packet(&[(reg::LINK_STATUS, self.link_status()), (reg::STREAM_STATUS, self.stream_status())]);
                out.push(Tx { src_port: port::REGMAP, dst: rx.src, data });
            }
            self.discard(rx.local_port, "link-speed");
            return;
        }
        if self.update_in_progress {
            // A1.8 (0022 §10): no session during an update; a run request is answered with
            // STREAM_STATUS reason 10, at most once per 100 ms (an answer to a non-owner, 0051)
            if kind == CcKind::Hp && d[4] & 1 != 0 && self.lim_update.allow(&rx.src, self.now) {
                let data = self.reg_packet_nonowner(&[(reg::STREAM_STATUS, self.stream_status())]);
                out.push(Tx { src_port: port::REGMAP, dst: rx.src, data });
            }
            self.discard(rx.local_port, "update");
            return;
        }
        let owner = self.session.as_ref().map(|s| s.owner);
        match owner {
            None => {
                if kind == CcKind::Hp && d[4] & 1 != 0 {
                    self.start_session(rx.src, out);
                    self.session.as_mut().unwrap().hpn.classify(be32(d, 0));
                    self.apply_cc(kind, d, out);
                } else if kind != CcKind::Hp {
                    let mut st = self.setup.get(&rx.src).cloned().unwrap_or_default();
                    st.apply_kept(kind, d);
                    self.setup.put(rx.src, st);
                }
            }
            Some(o) if o == rx.src => {
                let mut no_edge = false;
                if kind == CcKind::Hp {
                    match self.session.as_mut().unwrap().hpn.classify(be32(d, 0)) {
                        HpVerdict::Accept => {}
                        HpVerdict::Discard => {
                            // B11.6a numbered mode: discarded with no effect (B11.1: not even the watchdog)
                            // and counted; a release in it still unkeys (0022 §72)
                            self.count("hp_stale");
                            self.discard(rx.local_port, "stale High Priority packet");
                            self.stale_release(d, out);
                            return;
                        }
                        HpVerdict::Resync => {
                            self.count("hp_resync");
                            self.logf("High Priority numbering resynchronised");
                            no_edge = true;
                        }
                    }
                }
                self.session.as_mut().unwrap().last_cc = self.now;
                self.hp_no_edge = no_edge;
                self.apply_cc(kind, d, out);
                self.hp_no_edge = false;
            }
            Some(_) => {
                self.takeover(rx.src, out);
                if kind == CcKind::Hp {
                    self.session.as_mut().unwrap().hpn.classify(be32(d, 0));
                }
                self.apply_cc(kind, d, out);
            }
        }
    }

    fn start_session(&mut self, host: Host, out: &mut Vec<Tx>) {
        self.rf_test_end("session start");
        let same = self.last_owner == Some(host);
        if self.rx_side_host != Some(host) && !same {
            (self.antenna, self.atu_mode) = (1, 0); // 0099, 0100: another host gets the defaults (B5.2)
            self.preamp = 0; // 0101: P-RF-5 default for another host
        }
        self.rx_side_host = Some(host);
        let mut s = if same { self.carried.take().unwrap_or_default() } else { Settings::default() };
        let kept: Vec<(Host, Settings)> = self.setup.take_all();
        for (h, st) in kept {
            if h == host {
                s.merge(st);
            }
        }
        if !(same && self.counters_continue) {
            self.seq.clear();
        }
        self.carried = None;
        let had_general = s.general.is_some();
        self.session = Some(Session {
            owner: host,
            last_cc: self.now,
            s,
            next_status: self.now,
            next_ddc: self.now,
            record_sent: false,
            port_not_honoured: false,
            arm_confirmed_at: None,
            keyed_at: None,
            last_hp: self.now,
            rx_seq: [None; 2],
            hpn: HpNum::default(),
        });
        // counted from the start of the running session (Table M-6)
        self.stats.remove("gap_1027");
        self.stats.remove("gap_1029");
        self.last_owner = Some(host);
        self.check_ports();
        let t = self.token;
        self.push(&[(reg::TX_ARM_TOKEN, t)], out);
        if had_general {
            self.send_unasked_record(out);
        }
        self.logf(&format!("session start {host}"));
    }

    fn takeover(&mut self, newhost: Host, out: &mut Vec<Tx>) {
        let old = self.session.as_ref().unwrap().owner;
        let old_dest = self.reg_dest().unwrap();
        self.unkey(unkey::ARM_DROPPED, out);
        // A2.4 step 1 applies in full, armed or not (0022 §79).
        self.arm.state = 0;
        self.arm.drop = drop::TAKEOVER;
        self.new_token();
        let pairs = [(reg::TX_ARM_STATE, self.arm.word()), (reg::TX_ARM_TOKEN, self.token)];
        for i in 0..3u64 {
            let data = self.reg_packet(&pairs);
            let t = Tx { src_port: port::REGMAP, dst: old_dest, data };
            if i == 0 {
                out.push(t);
            } else {
                self.scheduled.push((self.now + i * 10 * MS, t));
            }
        }
        // the repeated notice continues the old session's counter towards the old owner (0051)
        self.old_seq = *self.seq.get(&port::REGMAP).unwrap_or(&0);
        let notice = self.reg_packet_noseq(&pairs);
        self.old_owner_notice = Some((old, old_dest.port(), self.now + 5 * S, 0, notice));
        self.count("takeovers");
        // A2.4: at most one log entry per second per pair of hosts, with a count (0022 §3)
        let key = if old <= newhost { (old, newhost) } else { (newhost, old) };
        let now = self.now;
        let due = self.takeover_log.get(&key).map_or(true, |(last, _)| now >= last + S);
        if due {
            let since = self.takeover_log.get(&key).map_or(0, |(_, n)| *n);
            self.takeover_log.insert(key, (now, 0));
            let more = if since > 0 { format!(" (+{since} more since the last entry)") } else { String::new() };
            self.logf(&format!("takeover {old} -> {newhost}{more}"));
        } else if let Some(e) = self.takeover_log.get_mut(&key) {
            e.1 += 1;
        }
        // TX settings back (A3.6a); RX settings kept (A2.4 step 4)
        self.reset_tx_settings();
        self.keyer.reset();
        self.rx_side_host = Some(newhost); // 0099, 0100: kept at a takeover
        let s = self.session.as_mut().unwrap();
        s.owner = newhost;
        s.last_cc = self.now;
        s.record_sent = false;
        s.arm_confirmed_at = None;
        s.keyed_at = None;
        s.rx_seq = [None; 2];
        s.hpn = HpNum::default();
        s.s.hp.ptt = false;
        s.s.hp.last_ptt1_at = None;
        s.s.hp.cwx_req = false;
        s.s.hp.last_cwx1_at = None;
        s.s.hp.cwx_ignored = false;
        if let Some(g) = s.s.general.as_mut() {
            g.raw[31] = 0;
            g.raw[32] = 0;
        }
        self.seq.clear();
        self.last_owner = Some(newhost);
    }

    fn reg_packet_noseq(&self, pairs: &[(u16, u32)]) -> Vec<u8> {
        let mut v = vec![0u8; 4];
        for (a, d) in pairs {
            v.extend_from_slice(&a.to_be_bytes());
            v.extend_from_slice(&d.to_be_bytes());
        }
        v
    }

    fn check_ports(&mut self) {
        // B2.3: bytes 5–12, 15–22, 29–30: zero or default honoured; else not honoured, bit 17.
        let defaults: [(usize, u16); 9] = [(5, 1025), (7, 1026), (9, 1027), (11, 1025), (15, 1029),
                                           (17, 1035), (19, 1026), (21, 1027), (29, 7250)];
        let Some(s) = self.session.as_ref() else { return };
        let Some(g) = s.s.general.as_ref() else { return };
        let mut bad = Vec::new();
        for (i, def) in defaults {
            let v = be16(&g.raw, i);
            if v != 0 && v != def {
                bad.push((i, v));
            }
        }
        if !bad.is_empty() {
            self.session.as_mut().unwrap().port_not_honoured = true;
            for (i, v) in bad {
                let what = if v == port::MGMT { " (management port: conflict)" } else { "" };
                self.logf(&format!("General bytes {i}-{}: port {v} not honoured{what}", i + 1));
            }
        }
    }

    fn send_unasked_record(&mut self, out: &mut Vec<Tx>) {
        let Some(dst) = self.reg_dest() else { return };
        if let Some(&t) = self.last_unasked.get(&dst) {
            if self.now.saturating_sub(t) < S {
                self.count("rec_suppressed");
                return;
            }
        }
        self.last_unasked.insert(dst, self.now);
        let mut pairs = Vec::with_capacity(cap::LEN);
        for (i, v) in self.record.iter().enumerate() {
            pairs.push((i as u16, *v));
        }
        let data = self.reg_packet(&pairs);
        out.push(Tx { src_port: port::REGMAP, dst, data });
        if let Some(s) = self.session.as_mut() {
            s.record_sent = true;
        }
    }

    fn apply_cc(&mut self, kind: CcKind, d: &[u8], out: &mut Vec<Tx>) {
        let before_ddc = self.ddc0_reason();
        match kind {
            CcKind::General => {
                let ts_before = self.tx_state_word();
                let first = !self.session.as_ref().unwrap().record_sent;
                let s = self.session.as_mut().unwrap();
                let g = General { raw: d.to_vec() };
                if g.wd_bit() {
                    s.s.wd_general_seen = true;
                }
                s.s.general_seen = true;
                let pa_was = s.s.general.as_ref().map_or(false, |g| g.pa_enable());
                // B3.8: a General packet whose byte 37 bit [3] differs from discovery byte 21 (the phase word): the
                // mismatch is logged when it begins (reason 13 while it stands)
                let word_was = s.s.general.as_ref().map_or(true, |g| g.b(37) & 0b1000 != 0);
                let word_now = g.b(37) & 0b1000 != 0;
                s.s.general = Some(g);
                if word_was && !word_now {
                    self.logf("General byte 37 bit 3 = 0: phase word mismatch");
                }
                self.check_ports();
                if first {
                    self.send_unasked_record(out);
                }
                let pa_now = self.session.as_ref().unwrap().s.general.as_ref().unwrap().pa_enable();
                let keyed = self.tx.keyed;
                if pa_was && !pa_now {
                    self.unkey(unkey::PA_DISABLED, out);
                }
                // Table B8-2: TX_STATE on every change; PA enable is its bit 4 (pushed by the unkey where it keyed)
                let ts = self.tx_state_word();
                if ts != ts_before && !(keyed && pa_was && !pa_now) {
                    self.push(&[(reg::TX_STATE, ts)], out);
                }
                let w = self.watchdog_state();
                self.push(&[(reg::WATCHDOG_STATE, w)], out);
            }
            CcKind::Ddc => self.session.as_mut().unwrap().s.ddc = Some(d.to_vec()),
            CcKind::Duc => {
                self.rx_att_write(d[59], out);
                self.session.as_mut().unwrap().s.duc = Some(d.to_vec());
                // B10.5a item 1 (0046): once per DUC-specific packet that carries S > 60
                if d.len() > 9 && d[9] > 60 {
                    self.count("cw_speed_clamped");
                    self.logf(&format!("CW speed {} used as 60", d[9]));
                }
                let (set, break_in) = self.keyer_settings();
                self.keyer.set = set;
                // Table B10-1 bytes 11-12 (0022 §83 item 1): used with break-in set only. The model
                // logs and counts the clamp; it has no hang delay itself.
                let hang = if d.len() > 12 { be16(d, 11) } else { 0 };
                if break_in && hang > 2000 {
                    self.count("cw_hang_clamped");
                    self.logf(&format!("CW hang delay {hang} clamped to 2000"));
                }
            }
            CcKind::Hp => {
                self.gap(port::HIGH_PRIORITY, be32(d, 0));
                self.apply_hp(d, out)
            }
        }
        if self.ddc0_reason() != before_ddc {
            let w = self.stream_status();
            self.push(&[(reg::STREAM_STATUS, w)], out);
        }
    }

    fn apply_hp(&mut self, d: &[u8], out: &mut Vec<Tx>) {
        let run = d[4] & 1 != 0;
        if !run {
            self.end_session(drop::RUN_CLEARED, false, out);
            return;
        }
        if self.holds("P-RF-4") {
            self.fe_att_request(d[1443], out); // 0101: byte 1443, the RX step attenuator
        }
        let ptt = d[4] & 0b10 != 0;
        let now = self.now;
        if let Some(l) = self.keylog.as_mut() {
            l.hp.push((now, be32(d, 0), d[4], d[5]));
        }
        let s = self.session.as_mut().unwrap();
        s.last_hp = now;
        let was = s.s.hp.ptt;
        s.s.hp.ptt = ptt;
        s.s.hp.ddc0_phase = be32(d, 9);
        let duc_was = s.s.hp.duc0_phase;
        s.s.hp.duc0_phase = be32(d, 329);
        let duc_new = s.s.hp.duc0_phase;
        s.s.hp.drive = d[345];
        let t_ref = s.s.hp.last_ptt1_at.or(s.arm_confirmed_at);
        if ptt {
            s.s.hp.last_ptt1_at = Some(now);
        }
        self.rf_on_frequency(duc_was != duc_new, out);
        if !ptt && was {
            // rf.log "ptt_release" (model only): the PTT bit's 1->0 as the radio saw it, before its unkey (gate 363
            // N1: T-A3-76 tells a release seen and not acted on from one never seen)
            self.rf.note(now, "ptt_release", 1);
        }
        if ptt && !was {
            // B11.6a unnumbered rule: t_edge - t_ref >= 10 ms (exact on the model); a 0->1 in the packet that
            // resynchronises is ignored and not latched
            let ok_10ms = t_ref.map_or(true, |t| now.saturating_sub(t) >= 10 * MS);
            // rf.log "ptt_edge" (model only): the verdict of B11.6a on this 0->1 edge, 1 accepted (a TX request
            // that goes on to the key rule of A3.1a and the RF path), 0 ignored and not latched (T-B11-13)
            self.rf.note(now, "ptt_edge", (ok_10ms && !self.hp_no_edge) as u32);
            if ok_10ms && !self.hp_no_edge {
                self.try_key(out);
            }
        } else if !ptt && was && self.tx.keyed && self.tx.source == 1 {
            self.unkey(unkey::RELEASED, out);
        } else if !ptt && was && !self.tx.keyed && self.rf.pending.map_or(false, |p| p.source == 1) {
            self.rf.pending = None; // released during the wait: no key, not latched (A3.9a item 3)
            let w = self.tx_state_word();
            self.push(&[(reg::TX_STATE, w)], out);
        }
        self.cwx_input(d[5], out);
    }

    /// B11.6a "Release in a discarded packet" (0022 §72): a 0 of the PTT bit, or of the CWX request, while
    /// keyed by that request unkeys (reason 1, arm kept) and counts hp_release. The bit then counts as 1 until
    /// an accepted packet reads 0 (the session's PTT state stays 1).
    fn stale_release(&mut self, d: &[u8], out: &mut Vec<Tx>) {
        if !self.tx.keyed && self.rf.pending.map_or(false, |p| p.source == 1) && d[4] & 0b10 == 0 {
            self.rf.pending = None; // a release while the key still waits: no key (the bit counts as 1)
            self.count("hp_release");
            return;
        }
        if !self.tx.keyed {
            return;
        }
        let ptt0 = self.tx.source == 1 && d[4] & 0b10 == 0;
        let cwx0 = self.tx.source == SRC_CWX && !(d[5] & 1 != 0 && d[5] & 0b110 != 0);
        if ptt0 || cwx0 {
            self.unkey(unkey::RELEASED, out);
            self.count("hp_release");
        }
    }

    // ---------- CWX keyer (B10.5a; 0046) ----------
    fn log_key(&mut self, t: u64, on: bool) {
        if let Some(l) = self.keylog.as_mut() {
            l.key.push((t, on));
        }
    }

    /// Keyer settings from the owner's DUC-specific packet (byte 5 bits [3], [5], [6]; bytes
    /// 9, 10). Break-in is byte 5 bit [7].
    fn keyer_settings(&self) -> (keyer::Settings, bool) {
        let d = self.session.as_ref().and_then(|s| s.s.duc.as_ref());
        let b = |i: usize| d.map_or(0, |d| d.get(i).copied().unwrap_or(0));
        let b5 = b(5);
        (keyer::Settings { iambic: b5 & 0x08 != 0, mode_b: b5 & 0x20 != 0, strict: b5 & 0x40 != 0,
                           speed: b(9), weight: b(10) }, b5 & 0x80 != 0)
    }

    fn cwx_input(&mut self, b5: u8, out: &mut Vec<Tx>) {
        let (set, _) = self.keyer_settings();
        self.keyer.set = set;
        let cwx = b5 & 1 != 0;
        // bit [0] clear: bits [1], [2] ignored; speed 0: CWX keys nothing (Table B10-1)
        let on = cwx && set.speed != 0;
        let (mut dot, mut dash) = (on && b5 & 2 != 0, on && b5 & 4 != 0);
        let now = self.now;
        // B11.6a unnumbered rule for the CWX request: a 0->1 edge counts only if t_edge - t_ref
        // >= 10 ms (t_ref: the latest earlier packet with the request at 1, else the arm
        // confirmation); a failed edge is ignored, the request counts as 1 for the next edge
        let req = b5 & 1 != 0 && b5 & 6 != 0;
        if let Some(s) = self.session.as_mut() {
            let hp = &mut s.s.hp;
            let t_ref = hp.last_cwx1_at.or(s.arm_confirmed_at);
            if req && !hp.cwx_req {
                hp.cwx_ignored = !t_ref.map_or(true, |t| now.saturating_sub(t) >= 10 * MS);
            }
            if !req {
                hp.cwx_ignored = false;
            }
            if req {
                hp.last_cwx1_at = Some(now);
            }
            hp.cwx_req = req;
            if hp.cwx_ignored {
                dot = false;
                dash = false;
            }
        }
        if self.tx.keyed && self.tx.source == 1 && self.ptt_cw {
            // B10.5b, break-in clear, CW selected: the keyer inside the PTT transmission, once the RF path is ready
            let any = dot || dash;
            if !self.ptt_cw_ready {
                if any {
                    self.ptt_cw_block = true;
                }
                return;
            }
            if self.ptt_cw_block {
                if any {
                    return;
                }
                self.ptt_cw_block = false;
            }
            let mut ko = Vec::new();
            self.keyer.input(now, dot, dash, &mut ko);
            self.apply_keyer(ko, out);
            return;
        }
        let mut ko = Vec::new();
        // while the first element is held until RF the keyer's time stands still (B10.5a item 4): the paddles are
        // recorded at the hold time and nothing advances
        let t_in = self.cw_hold.unwrap_or(now);
        self.keyer.input(t_in, dot, dash, &mut ko);
        self.apply_keyer(ko, out);
    }

    fn run_keyer(&mut self, now: u64, out: &mut Vec<Tx>) {
        if self.cw_hold.is_some() || self.keyer.next_due().map_or(true, |t| t > now) {
            return;
        }
        let mut ko = Vec::new();
        self.keyer.advance(now, &mut ko);
        self.apply_keyer(ko, out);
    }

    /// The conditions of A3.1a other than the arm, for an ATU tune start (NOT_KEYABLE).
    fn atu_keyable(&self) -> bool {
        let Some(s) = self.session.as_ref() else { return false };
        let freq = phase_to_hz(s.s.hp.duc0_phase).round() as u32;
        let inside = self.in_range(freq);
        let pa = s.s.general.as_ref().map_or(false, |g| g.pa_enable());
        inside && pa && self.mode_class != 0 && self.tx_may_key() && !self.update_in_progress
            && !self.faults.in_fault() && self.faults.inhibit == 0
    }

    /// The conditions of A3.1a for a keyer element, as far as modelled (as try_key, with
    /// break-in set: CWX keys by itself, B10.5b).
    fn cwx_may_key(&self) -> bool {
        let Some(s) = self.session.as_ref() else { return false };
        let freq = phase_to_hz(s.s.hp.duc0_phase).round() as u32;
        let inside = self.in_range(freq);
        let pa = s.s.general.as_ref().map_or(false, |g| g.pa_enable());
        let enc_ok = s.s.general.as_ref().map_or(true, |g| g.b(37) & 0b1000 != 0);
        let eer = s.s.duc.as_ref().map_or(false, |d| d[5] & 1 != 0);
        let (_, break_in) = self.keyer_settings();
        self.tx_may_key() && self.arm.state == 1 && s.arm_confirmed_at.is_some() && inside && pa
            && enc_ok && !eer && self.mode_class != 0 && !self.update_in_progress && break_in
            && !(self.tx.keyed && self.tx.source != SRC_CWX)
    }

    fn apply_keyer(&mut self, ko: Vec<keyer::Out>, out: &mut Vec<Tx>) {
        for o in ko {
            match o {
                keyer::Out::On(t) if self.tx.keyed && self.tx.source == 1 && self.ptt_cw => {
                    // an element inside the PTT transmission (B10.5b): RF on, SEND and T/R already in TX
                    self.hw.tx_levels = true;
                    self.log_key(t, true);
                    self.rf.note(t, "rf", 1);
                }
                keyer::Out::Off(t, _) if self.tx.keyed && self.tx.source == 1 && self.ptt_cw => {
                    if self.hw.tx_levels {
                        self.hw.tx_levels = false;
                        self.log_key(t, false);
                        self.rf.note(t, "rf", 0);
                        self.last_unkey_at = Some(t); // RF commanded ends with the element: t_blank from here (A3.9a item 6)
                    }
                }
                keyer::Out::On(t) => {
                    if !self.cwx_may_key() {
                        self.keyer.stop(t, &mut Vec::new());
                        continue;
                    }
                    self.now = self.now.max(t);
                    if self.tx.keyed && self.tx.source == SRC_CWX {
                        // inside the continuous transmission (the hang delay): no sequence, RF at once (A3.4d)
                        self.hang_until = None;
                        self.hw.tx_levels = true;
                        self.log_key(t, true);
                        self.rf.note(t, "rf", 1);
                        continue;
                    }
                    if self.rf.pending.is_some() {
                        // another source's key waits (it holds the transmission, A3.9a item 3): refused, not
                        // latched; the keyer stops, the next element needs a new request edge (A3.1a)
                        self.keyer.stop(t, &mut Vec::new());
                        continue;
                    }
                    // the first element of a transmission is the key of A3.1a: the A3.9a item 4 sequence, the keyer
                    // held until RF is enabled (B10.5a item 4)
                    let f = self.session.as_ref().map_or(0, |s| phase_to_hz(s.s.hp.duc0_phase).round() as u32);
                    let target = crate::rfpath::state_of(f, &cap::TX_BANDS);
                    self.rf.pending = Some(crate::rfpath::Pending { source: SRC_CWX, edge: t, target, key_at: None, send_at: None });
                    self.cw_hold = Some(t);
                    self.rf_tick(out);
                }
                keyer::Out::Off(t, why) => {
                    if !(self.tx.keyed && self.tx.source == SRC_CWX) {
                        continue;
                    }
                    if why == keyer::Off::Cap {
                        self.logf("CWX paddle bit held over 1 s: unkey (B10.5a)");
                        let saved = self.now;
                        self.now = t;
                        self.unkey(unkey::CW_CAP, out);
                        self.now = saved.max(t);
                        continue;
                    }
                    if let Some(d) = self.straight_delta.take() {
                        self.cw_off_at = Some(t + d); // the straight key's first element: its full held length
                        continue;
                    }
                    // the end of a mark: RF off; the transmission (TX_STATE bit 0) continues for the hang delay
                    // (A3.4d; spec 30 Nov: bit 0 does not follow RF per element), SEND and T/R stay in TX
                    self.hw.tx_levels = false;
                    self.log_key(t, false);
                    self.rf.note(t, "rf", 0);
                    self.last_unkey_at = Some(t); // RF commanded ends with the element (A3.9a item 6)
                    let hang = self.session.as_ref().and_then(|s| s.s.duc.as_ref())
                        .map_or(0, |d| if d.len() > 12 { be16(d, 11).min(2000) } else { 0 }) as u64;
                    if hang == 0 {
                        let saved = self.now;
                        self.now = t;
                        self.keyer_ends = true;
                        self.unkey(unkey::RELEASED, out); // a hang delay of 0: every element its own transmission
                        self.keyer_ends = false;
                        self.now = saved.max(t);
                    } else {
                        self.hang_until = Some(t + hang * MS);
                    }
                }
                keyer::Out::Released(_) => {} // the transmission ends with the hang delay (tick)
            }
        }
    }

    /// The key rule of A3.1a, as far as modelled.
    fn try_key(&mut self, out: &mut Vec<Tx>) {
        let Some(s) = self.session.as_ref() else { return };
        let freq = phase_to_hz(s.s.hp.duc0_phase).round() as u32; // within the phase-word resolution
        let inside = self.in_range(freq);
        self.tx.outside = !inside;
        let pa = s.s.general.as_ref().map_or(false, |g| g.pa_enable());
        let enc_ok = s.s.general.as_ref().map_or(true, |g| g.b(37) & 0b1000 != 0);
        // B10.6 Table B10-1: EER, a DUC0 rate other than 192 ksps or bits other than 24 stand as a refusal: the PTT does
        // not key (A3.1a: PTT with DUC I&Q)
        let duc_refused = self.duc_refusal() != 0;
        // above Table A3-2: an input that cannot be read refuses the key, not latched (A3.1a), while it stays so
        let readable = crate::safety::unreadable(&self.sensors.seen(false)).is_none();
        let ok = self.tx_may_key() && self.arm.state == 1 && s.arm_confirmed_at.is_some()
            && inside && pa && enc_ok && !duc_refused && self.mode_class != 0 && !self.tx.keyed
            && self.rf.pending.is_none() && !self.update_in_progress && readable;
        if ok {
            // A3.9a items 3, 4: the key waits for the RF path (TX state, T/R relay, settle, SEND, RF delay)
            let target = crate::rfpath::state_of(freq, &cap::TX_BANDS);
            let now = self.now;
            self.rf.pending = Some(crate::rfpath::Pending { source: 1, edge: now, target, key_at: None, send_at: None });
            self.rf_tick(out);
            return;
        }
        let w = self.tx_state_word();
        self.push(&[(reg::TX_STATE, w)], out);
    }

    fn on_duc_iq(&mut self, rx: &Rx, out: &mut Vec<Tx>) {
        let owner = self.session.as_ref().map(|s| s.owner);
        if owner != Some(rx.src) {
            self.count("duc_foreign");
            self.count("drop_1029");
            // B10.7 (0074): the source, at most once per second per source
            if self.duc_foreign_log.get(&rx.src).map_or(true, |t| self.now >= t + S) {
                if self.duc_foreign_log.len() > 4096 {
                    self.duc_foreign_log.clear();
                }
                self.duc_foreign_log.insert(rx.src, self.now);
                self.logf(&format!("DUC I&Q from {} discarded: not the owner", rx.src));
            }
            self.maybe_notice(rx.src, out);
            return;
        }
        if rx.data.len() < 1444 {
            self.discard(port::DUC_IQ, "short");
            return;
        }
        self.last_owner_duc = Some(self.now);
        if self.tx.keyed {
            self.set_ddc0_pause(true, out); // a DUC stream that starts while keyed: DDC0 pauses from here to the unkey
        }
        self.gap(port::DUC_IQ, be32(rx.data, 0));
        if !self.tx_may_key() {
            // B10.7: while TX is not calibrated the owner's DUC I&Q is discarded and counted.
            self.count("duc_not_tx");
            self.discard(port::DUC_IQ, "tx-not-calibrated");
        } else if self.tx.keyed && self.tx.source == 1 && self.ptt_cw {
            // B10.5b: CW selected, break-in clear: DUC I&Q sent inside the PTT transmission is not transmitted, counted
            self.count("duc_cw_drop");
            self.discard(port::DUC_IQ, "cw-selected");
        } else if !self.tx.keyed && self.duc_refusal() != 0 {
            // B10.6: a refused DUC-specific packet: DUC I&Q not accepted until a valid one (a refusal that arrives
            // while keyed lets the transmission go on, B10.6, 0022 §87 item 8)
            self.discard(port::DUC_IQ, "duc-refused");
        } else {
            // the DUC FIFO (B10.7, B11.7): unkeyed the latest 25 ms, keyed whole packets up to its capacity
            let now = self.now;
            self.duc_fifo.capacity_keyed = if self.provisional_ptim2() { crate::duc::DEPTH_UNKEYED } else { 0 };
            let (accepted, dropped) = self.duc_fifo.push(now, be32(rx.data, 0), self.tx.keyed);
            self.count_n("duc_fifo_drop", dropped);
            if !accepted {
                self.discard(port::DUC_IQ, "fifo-full");
                return;
            }
            if !(self.hw.tx_levels && self.tx.source == 1) {
                return;
            }
            // keyed by PTT with RF enabled: the samples fed to the DUC (A3.4c; the model's PA, pa.rs)
            let drive = self.session.as_ref().map_or(0, |s| s.s.hp.drive);
            let now = self.now;
            let drive = self.meas_drive(self.drive_cap.map_or(drive, |c| drive.min(c))); // 0085, 0105
            self.last_drive = drive;
            self.pa.push_packet(now, rx.data, drive);
            if rx.data[4..].iter().any(|b| *b != 0) {
                // A3.9a item 6: RF commanded up to the last non-zero sample *fed* to the DUC: this packet's last
                // sample is fed once the FIFO has drained up to it (192 samples per ms), not at its arrival; when the
                // host's I&Q stops the FIFO runs dry there and zeros are fed (an underflow, T-A3-57)
                let fed_us = self.duc_fifo.fill() as u64 * 1000 / crate::duc::SAMPLES_PER_MS;
                self.last_nonzero_duc = Some(now + fed_us);
            } else if self.last_nonzero_duc.is_none() {
                self.last_nonzero_duc = Some(0); // DUC I&Q came, all zero: RF not commanded (after t_blank from 0)
            }
        }
    }

    fn maybe_notice(&mut self, src: Host, out: &mut Vec<Tx>) {
        if let Some((h, port, until, last, pkt)) = self.old_owner_notice.clone() {
            if h == src && self.now < until && (last == 0 || self.now - last >= 100 * MS) {
                let mut data = pkt.clone();
                let seq = self.old_seq;
                self.old_seq = seq.wrapping_add(1);
                data[..4].copy_from_slice(&seq.to_be_bytes());
                out.push(Tx { src_port: port::REGMAP, dst: SocketAddrV4::new(*h.ip(), port), data });
                self.old_owner_notice = Some((h, port, until, self.now, pkt));
            }
        }
    }

    // ---------- register map ----------
    fn on_regmap(&mut self, rx: &Rx, out: &mut Vec<Tx>) {
        let d = rx.data;
        if d.len() < 10 {
            self.discard(port::REGMAP, "short");
            return;
        }
        let owner = self.session.as_ref().map(|s| s.owner);
        let is_owner = owner == Some(rx.src);
        if !is_owner && rx.src.port() == port::REGMAP {
            self.count("reg7250_drop");
            self.discard(port::REGMAP, "from-port-7250");
            return;
        }
        if !is_owner {
            self.maybe_notice(rx.src, out);
        }
        let n = (d.len() - 4) / 6;
        let mut answer: Vec<(u16, u32)> = Vec::new();
        let mut cap_req = false;
        let mut not_owner_answer = false;
        for i in 0..n {
            let a = be16(d, 4 + 6 * i);
            let v = be32(d, 6 + 6 * i);
            if a == reg::PADDING || (a == 0 && v == 0) {
                continue;
            }
            match self.write(a, v, is_owner, out) {
                W::Answer(pairs) => answer.extend(pairs),
                W::Record => {
                    cap_req = true;
                    answer.push((reg::CAP_REQUEST, v));
                }
                W::Reject(val, reason) => {
                    if reason == wr::NOT_OWNER {
                        not_owner_answer = true;
                    }
                    self.write_rejects = self.write_rejects.wrapping_add(1);
                    answer.push((a, val));
                    answer.push((reg::WRITE_STATUS, (a as u32) << 16 | (self.write_rejects as u32) << 8 | reason as u32));
                }
            }
        }
        if answer.is_empty() {
            return;
        }
        let dst = if is_owner { self.reg_dest().unwrap() } else { rx.src };
        // B5.8: on a slow link each CAP_REQUEST is answered with LINK_STATUS and STREAM_STATUS under that answer's own
        // limit (100 ms per source, 10 per second in total), whether or not the record's own limit (1 s, B4.4) lets the
        // record go too (found by T-B4-16: the status answers had taken the record's allowance)
        if self.link_mbit < 100 && cap_req && self.link_answer_allowed(rx.src) {
            let pairs = [(reg::LINK_STATUS, self.link_status()), (reg::STREAM_STATUS, self.stream_status())];
            let data = if is_owner { self.reg_packet(&pairs) } else { self.reg_packet_nonowner(&pairs) };
            out.push(Tx { src_port: port::REGMAP, dst: rx.src, data });
        }
        if !is_owner {
            if cap_req {
                if !self.lim_cap.allow(&rx.src, self.now) {
                    self.count("cap_rate_drop");
                    self.discard(port::REGMAP, "cap-request-rate");
                    return;
                }
            } else if not_owner_answer && !self.lim_notowner.allow(&rx.src, self.now) {
                self.count("notowner_drop");
                self.discard(port::REGMAP, "not-owner-rate");
                return;
            }
        }
        if cap_req {
            for (i, v) in self.record.clone().iter().enumerate() {
                answer.push((i as u16, *v));
            }
        }
        for chunk in answer.chunks(240) {
            let data = if is_owner { self.reg_packet(chunk) } else { self.reg_packet_nonowner(chunk) };
            out.push(Tx { src_port: port::REGMAP, dst, data });
        }
    }

    /// B5.8: a slow-link status answer (LINK_STATUS and STREAM_STATUS) at most once per 100 ms per source and 10 per
    /// second in total; the two limits have different windows, so two limiters (one window held both: 10 per 100 ms).
    fn link_answer_allowed(&mut self, src: Host) -> bool {
        if !self.lim_link.check(&src, self.now) || !self.lim_link_total.check(&0, self.now) {
            return false;
        }
        self.lim_link.record(&src, self.now);
        self.lim_link_total.record(&0, self.now);
        true
    }

    pub fn group_present(&self, a: u16) -> bool {
        let g = (a >> 8) as u32;
        g < 32 && self.record[0x53] & (1 << g) != 0
    }

    /// Current value of a readable register, None if the address is not a register.
    pub fn read(&self, a: u16) -> Option<u32> {
        if (a as usize) < cap::LEN {
            return Some(self.record[a as usize]);
        }
        Some(match a {
            reg::CAP_REQUEST => 0,
            reg::STREAM_STATUS => self.stream_status(),
            reg::LINK_STATUS => self.link_status(),
            reg::WRITE_STATUS => 0,
            reg::TX_ARM_TOKEN => self.token,
            reg::TX_ARM => 0,
            reg::TX_ARM_STATE => self.arm.word(),
            reg::TX_STATE => self.tx_state_word(),
            reg::TX_MODE_CLASS => self.mode_class as u32,
            reg::KEYED_TIMEOUT => self.keyed_timeout_ms,
            reg::WATCHDOG_STATE => self.watchdog_state(),
            reg::SAFETY_STATE => self.faults.in_fault() as u32,
            reg::FAULT_CODE => self.faults.code as u32,
            reg::FAULT_FLAGS => self.faults.flags,
            reg::FAULT_CLASS => self.faults.class(),
            reg::TRIP_COUNT => self.faults.trip_count,
            reg::FAULT_CLEAR => 0,
            reg::LIMIT_STATUS => self.faults.status,
            reg::LIMIT_INHIBIT => self.faults.inhibit,
            // S2 and T3 have no value until P-PWR-2 (0074; Table B8-2, spec d619a19): they read 0 until then
            reg::LIMIT_SWR | reg::LIMIT_PA_TEMP if !self.holds_s2_t3() => 0,
            reg::LIMIT_TX_TIME..=reg::LIMIT_PA_TEMP => self.limit_in_force((a - reg::LIMIT_TX_TIME) as usize),
            // group 3: the HIS 85 sensors exist; values stay invalid (SENSOR_VALID 0) until the
            // calibration set holds P-SEN-1 (record telemetry, 0039). No separate supply current
            // input (telemetry bit 4 = 0), so 0x0305 has no register.
            // 0102: with a stored P-SEN-6 that gives PA temperature sensor 0 a law (Table P-4), TLM_PA_TEMP is the raw
            // word (SIM_CONV) converted by that law and SENSOR_VALID bit 2 is set; the others stay invalid
            0x0300 if self.pa_temp_law().is_some() => {
                let s = self.sensors.seen(self.hw.tx_levels);
                if s.missing >> 2 & 1 != 0 {
                    0
                } else {
                    let raw = crate::safety::raw_of("pa_temp_mc", s.pa_temp_mc as i64);
                    self.pa_temp_law().map_or(0, |l| l.eng(raw)) as i32 as u32
                }
            }
            reg::SENSOR_VALID => {
                let miss = self.sensors.seen(self.hw.tx_levels).missing;
                let mut v = 0u32;
                // 0095 point 6 (applied/all b4dbdc0): bits 0, 1 (forward, reverse power) and 3 (supply voltage) follow
                // the record of this session: valid where cal_info bits 1, 2 and 4 carry their constants (P-SEN-1
                // alone suffices); bits 2, 5 and 7 need a conversion no Annex P entry gives yet
                let filled = self.record[0x57] >> 1 & 0xF; // fwd, rev, exciter, supply
                for (f, bit) in [(0, 0), (1, 1), (3, 3)] {
                    if filled >> f & 1 == 1 && miss >> bit & 1 == 0 {
                        v |= 1 << bit;
                    }
                }
                // 0102: the PA temperature by the stored P-SEN-6's law (Table P-4)
                if self.pa_temp_law().is_some() && miss >> 2 & 1 == 0 {
                    v |= 1 << 2;
                }
                v
            }
            0x0300..=0x0304 | 0x0306 => 0,
            reg::ATU_TUNE => 0,
            reg::ATU_STATE => self.atu_state(),
            reg::ANT_STATE if self.holds("P-ANT-1") => self.antenna as u32,
            reg::ANT_STATE => 0, // unknown until P-ANT-1 (Annex P)
            reg::ATU_MODE => if self.holds("P-ATU-1") { self.atu_mode as u32 } else { 0 },
            reg::RX_PREAMP if self.group_present(a) => self.preamp as u32,
            reg::FRONTEND_STATE if self.group_present(a) => self.fe_att as u32 | (self.preamp as u32) << 8,
            reg::ANT_SELECT => if self.holds("P-ANT-1") { self.antenna as u32 } else { 0 },
            _ => return None,
        })
    }

    /// 5 unknown while the ATU latches are unwritten (P-ATU-1 not set; Annex P, 0032).
    /// 0127: 5 as well after a 5-byte RF_PATH_TEST wrote the latches, until the next start.
    pub fn atu_state(&self) -> u32 {
        if self.holds("P-ATU-1") && !self.rf_latches_written { self.atu.state } else { 5 }
    }

    fn limit_in_force(&self, i: usize) -> u32 {
        let s = self.session_limits[i];
        if i == 1 {
            // 0118 point 3: for the band of DUC0's frequency, when it lies in a TX range, the strictest of the band's
            // built-in, persistent and session values (point 2); else the session value in force (the loosest
            // persistent value after a 0)
            return match self.fwd_band() {
                Some(b) => {
                    // 0128: at 50 MHz under the flag the band's 0 W is no limit; the flag's cap acts (l_band_mw)
                    let p = if self.meas_50(b) { None } else { self.band_c3_mw(b) }.unwrap_or(self.persistent_limits[1]);
                    if s == 0 { p } else { s.min(p) }
                }
                None => if s == 0 { self.fwd_loosest_mw() } else { s },
            };
        }
        let p = self.persistent_limits[i];
        if s == 0 { p } else { s.min(p) }
    }

    fn write(&mut self, a: u16, v: u32, is_owner: bool, out: &mut Vec<Tx>) -> W {
        let present = self.group_present(a);
        let known = present && self.read(a).is_some();
        let cur = if known { self.read(a).unwrap() } else { 0 };
        if self.update_in_progress && a != reg::CAP_REQUEST {
            return W::Reject(cur, wr::BUSY);
        }
        if a == reg::CAP_REQUEST {
            return if v == 1 { W::Record } else { W::Reject(0, wr::BAD_VALUE) };
        }
        if !is_owner {
            return W::Reject(cur, wr::NOT_OWNER);
        }
        if !known {
            return W::Reject(0, wr::UNKNOWN_ADDRESS);
        }
        match a {
            reg::TX_ARM => W::Answer(self.write_arm(v, out)),
            reg::TX_MODE_CLASS => {
                if !(1..=4).contains(&v) {
                    return W::Reject(cur, wr::BAD_VALUE);
                }
                if v as u8 != self.mode_class && self.tx.keyed {
                    self.unkey(unkey::MODE_CLASS, out);
                }
                self.mode_class = v as u8;
                W::Answer(vec![(a, v)])
            }
            reg::KEYED_TIMEOUT => {
                if !(100..=500).contains(&v) {
                    return W::Reject(cur, wr::BAD_VALUE);
                }
                self.keyed_timeout_ms = v;
                W::Answer(vec![(a, v)])
            }
            reg::FAULT_CLEAR => {
                // A3.5 "Clearing": the current code, every flagged code class 1 and its condition gone, 10 s since
                // the latest entry; else NOT_CLEARABLE and nothing cleared; another value BAD_VALUE. With no fault,
                // writing the current code (0) is NOT_CLEARABLE (SF-09). A clear does not re-arm.
                let (now, keyed, t) = (self.now, self.tx.keyed, self.sensors.pa_temp_mc);
                let gone = |c: u8| match c {
                    crate::safety::code::SWR_REPEATED => !keyed,
                    crate::safety::code::PA_OVERTEMP => t < crate::safety::sim::T4_MC - crate::safety::sim::HYST_MC,
                    crate::safety::code::WDT_RESET_AT_START => true,
                    _ => false,
                };
                match self.faults.clear(v, now, gone) {
                    Ok(()) => {
                        self.logf("fault cleared");
                        let p = self.fault_pairs();
                        self.push(&p, out);
                        W::Answer(vec![(a, 0)])
                    }
                    Err(r) => W::Reject(cur, r),
                }
            }
            reg::LIMIT_TX_TIME..=reg::LIMIT_PA_TEMP => {
                let i = (a - reg::LIMIT_TX_TIME) as usize;
                // spec 7e4b018c: 1 to 999 are no SWR (below 1.0): BAD_VALUE, before NOT_CALIBRATED (B8.4's order)
                if a == reg::LIMIT_SWR && (1..1000).contains(&v) {
                    return W::Reject(cur, wr::BAD_VALUE);
                }
                // A1.12 item 4: S2 and T3 (P-PWR-2) are refused until the set holds them.
                if (a == reg::LIMIT_SWR || a == reg::LIMIT_PA_TEMP) && !self.holds_s2_t3() {
                    return W::Reject(cur, wr::NOT_CALIBRATED);
                }
                // 0118 point 1: LIMIT_FWD_POWER against the loosest band's persistent value
                let bound = if i == 1 { self.fwd_loosest_mw() } else { self.persistent_limits[i] };
                if v == 0 {
                    self.session_limits[i] = 0;
                } else if v > bound {
                    return W::Reject(cur, wr::LOOSER_LIMIT);
                } else {
                    self.session_limits[i] = v;
                }
                W::Answer(vec![(a, self.limit_in_force(i))])
            }
            reg::ATU_TUNE => match v {
                // A3.9b item 1 order: BUSY, NOT_OWNER, BAD_VALUE, NOT_CALIBRATED, NOT_ARMED, no-op,
                // KEYED, NOT_KEYABLE. The tune cycle itself is not modelled: once calibrated and
                // armed, a start is answered as the no-op with ATU_STATE (model gap).
                // 0 is always accepted and a no-op with no cycle running; its answer is the
                // pair of B8.4 only (ATU_STATE comes with a start's no-op only, item 1).
                0 => {
                    if self.tx.keyed && self.tx.source == SRC_ATU {
                        // an abort: reason 1, ATU_STATE 4 (0047)
                        self.unkey(unkey::RELEASED, out);
                    } else if self.rf.pending.map_or(false, |p| p.source == SRC_ATU) {
                        // aborted before its carrier (still waiting for the RF path): ends unkeyed, ATU_STATE 4
                        self.rf.pending = None;
                        self.atu.cycle = None;
                        self.atu.last_end = Some(self.now);
                        self.atu.state = 4;
                        self.tx.unkey = unkey::RELEASED;
                        let p = [(reg::TX_STATE, self.tx_state_word()), (reg::ATU_STATE, self.atu_state())];
                        self.push(&p, out);
                    }
                    W::Answer(vec![(a, 0)])
                }
                1 if !self.holds("P-ATU-1") => W::Reject(0, wr::NOT_CALIBRATED),
                1 if !self.armed() => W::Reject(0, wr::NOT_ARMED),
                1 if self.atu.cycle.is_some() || self.atu.last_end.map_or(false, |t| self.now < t + 2 * S) => {
                    // the no-op (cycle running or within 2 s of the end of the previous one)
                    let run = self.atu.cycle.is_some() as u32;
                    W::Answer(vec![(a, run), (reg::ATU_STATE, self.atu_state())])
                }
                // keyed, or another source's key waiting for the RF path (it holds the transmission, A3.9a item 3)
                1 if self.keying() => W::Reject(0, wr::KEYED),
                1 if !self.atu_keyable() => W::Reject(0, wr::NOT_KEYABLE),
                1 => {
                    let now = self.now;
                    let end_at = self.atu.sim_result.map(|_| now + self.atu.sim_after_us);
                    self.atu.cycle = Some((now, end_at, self.atu.sim_result == Some(true)));
                    self.atu.state = 2;
                    // A3.9b item 2: the TX state of the TX frequency and its settle before the tune carrier
                    let f = self.session.as_ref().map_or(0, |s| phase_to_hz(s.s.hp.duc0_phase).round() as u32);
                    let target = crate::rfpath::state_of(f, &cap::TX_BANDS);
                    self.rf.pending = Some(crate::rfpath::Pending { source: SRC_ATU, edge: now, target, key_at: None, send_at: None });
                    self.rf_tick(out);
                    W::Answer(vec![(a, 1), (reg::ATU_STATE, 2)])
                }
                _ => W::Reject(cur, wr::BAD_VALUE),
            },
            reg::RX_PREAMP if self.group_present(a) => {
                if v > 1 {
                    W::Reject(cur, wr::BAD_VALUE)
                } else if self.tx.keyed || self.rf.pending.is_some() {
                    W::Reject(cur, wr::KEYED)
                } else {
                    if self.preamp as u32 != v {
                        self.preamp = v as u8;
                        let now = self.now;
                        self.rf.note(now, "preamp", v);
                    }
                    let st = self.fe_att as u32 | v << 8;
                    W::Answer(vec![(a, v), (reg::FRONTEND_STATE, st)])
                }
            }
            reg::ANT_SELECT => {
                if !self.holds("P-ANT-1") {
                    W::Reject(0, wr::READ_ONLY)
                } else if !(1..=2).contains(&v) {
                    W::Reject(cur, wr::BAD_VALUE)
                } else if let Some(w) = self.rf_path_write_keyed(out) {
                    W::Reject(cur, w)
                } else {
                    if self.antenna as u32 != v {
                        self.antenna = v as u8;
                        let now = self.now;
                        self.rf.last_cmd = now;
                        self.rf.note(now, "ant", v);
                        let f = self.ddc_hz();
                        self.atu_follow(now, f); // 0103: the stored state is per antenna too
                    }
                    W::Answer(vec![(a, v), (reg::ANT_STATE, v)])
                }
            }
            reg::ATU_MODE => {
                if !self.holds("P-ATU-1") {
                    W::Reject(0, wr::NOT_CALIBRATED)
                } else if v > 1 {
                    W::Reject(cur, wr::BAD_VALUE)
                } else if self.atu.cycle.is_some() {
                    W::Reject(cur, wr::KEYED)
                } else if let Some(w) = self.rf_path_write_keyed(out) {
                    W::Reject(cur, w)
                } else {
                    self.atu_mode = v as u8;
                    self.atu.state = v; // 0 bypassed, 1 in line; a 4 ends here (0100)
                    let now = self.now;
                    let f = self.ddc_hz();
                    self.atu_follow(now, f);
                    W::Answer(vec![(a, v), (reg::ATU_STATE, self.atu_state())])
                }
            }
            _ => W::Reject(cur, wr::READ_ONLY),
        }
    }

    /// B10.2. Returns the answer pairs (TX_ARM_STATE, and the token on a change).
    fn write_arm(&mut self, v: u32, out: &mut Vec<Tx>) -> Vec<(u16, u32)> {
        if v == 0 {
            self.arm_due = None; // a waiting confirmation is withdrawn with the arm
            if self.armed() {
                self.drop_arm(drop::HOST_DISARM, out);
            }
            return vec![(reg::TX_ARM_STATE, self.arm.word())];
        }
        if v != self.token ^ ARM_MAGIC {
            self.arm.reject = arm::BAD_TOKEN;
            return vec![(reg::TX_ARM_STATE, self.arm.word())];
        }
        if self.armed() {
            return vec![(reg::TX_ARM_STATE, self.arm.word())]; // no-op, same generation
        }
        let s = self.session.as_ref().unwrap();
        let wd_written = s.s.general.as_ref().map_or(false, |g| g.wd_bit());
        // B10.2 item 3 order: BAD_TOKEN (above), NOT_RUNNING, WATCHDOG_DISABLED, IN_FAULT,
        // INHIBITED, PTT_ACTIVE, LEVEL_NOT_ACTIVE, MAINTENANCE, NO_MODE_CLASS,
        // TX_NOT_IMPLEMENTED, NOT_CALIBRATED. NOT_RUNNING is not set over P2 (Table B8-3);
        // level is not modelled (always passes); fault and inhibit from safety.rs; TX is implemented (0036).
        let reason = if !(wd_written && s.s.wd_general_seen) {
            arm::WATCHDOG_DISABLED
        } else if self.faults.in_fault() {
            arm::IN_FAULT
        } else if self.faults.inhibit != 0 {
            arm::INHIBITED
        } else if s.s.hp.ptt {
            arm::PTT_ACTIVE
        } else if self.update_in_progress || self.fw.trial.is_some() || self.reset_pending {
            // an update, an unconfirmed trial boot (A1.8, 0022 §10), and a commanded reset under way (A1.9, spec
            // 976e69e1: from its acceptance until the reset or its refusal with 59)
            arm::MAINTENANCE
        } else if self.mode_class == 0 {
            arm::NO_MODE_CLASS
        } else if !self.tx_may_key() || self.rf_latches_written {
            arm::NOT_CALIBRATED // 0127: after a 5-byte RF_PATH_TEST until the next start, also under the flag
        } else {
            arm::NONE
        };
        if reason != arm::NONE {
            self.arm.reject = reason;
            return vec![(reg::TX_ARM_STATE, self.arm.word())];
        }
        self.arm.reject = 0;
        if self.cfg.arm_confirm_delay_us > 0 {
            // the confirmation later, on the model's clock (tick): a PTT packet may cross it (T-B10-04)
            self.arm_due = Some(self.now + self.cfg.arm_confirm_delay_us);
            self.logf(&format!("arm accepted: its confirmation in {} us (--arm-confirm-delay-ms)", self.cfg.arm_confirm_delay_us));
            return vec![(reg::TX_ARM_STATE, self.arm.word())];
        }
        self.confirm_arm();
        vec![(reg::TX_ARM_STATE, self.arm.word())]
    }

    /// The arm confirmed: state 1, a new generation (B10.2 item 4); a PTT bit already 1 now does not key, a later
    /// 0->1 edge does (the edge logic of on_cc).
    fn confirm_arm(&mut self) {
        self.arm.state = 1;
        self.arm.reject = 0;
        self.arm.gen = self.arm.gen.wrapping_add(1);
        self.session.as_mut().unwrap().arm_confirmed_at = Some(self.now);
        self.logf("armed");
    }

    // ---------- time ----------
    pub fn tick(&mut self, now: u64) -> Vec<Tx> {
        self.now = now;
        let mut out = Vec::new();
        if self.app != App::Own {
            return out; // not this firmware (A1.8a item 3)
        }
        self.confirm_trial();
        if self.rf_test.map_or(false, |(_, _, last)| now.saturating_sub(last) >= 2 * S) {
            self.rf_test_end("2 s after the last RF_PATH_TEST");
        }
        if self.arm_due.map_or(false, |t| now >= t) {
            self.arm_due = None;
            if self.session.is_some() && !self.armed() {
                self.confirm_arm();
                let p = [(reg::TX_ARM_STATE, self.arm.word())];
                self.push(&p, &mut out);
            }
        }
        self.run_keyer(now, &mut out);
        if let Some(t) = self.cw_off_at {
            if now >= t {
                self.cw_off_at = None;
                self.apply_keyer(vec![keyer::Out::Off(t, keyer::Off::Element)], &mut out);
            }
        }
        if let Some(h) = self.hang_until {
            if now >= h && !self.hw.tx_levels && self.tx.keyed && self.tx.source == SRC_CWX {
                // no element within the hang delay: the continuous transmission ends (A3.4d, A3.9a item 4)
                self.keyer_ends = true;
                self.unkey(unkey::RELEASED, &mut out);
                self.keyer_ends = false;
            }
        }
        self.rf_tick(&mut out);
        self.telemetry_tick(now, &mut out);
        if self.tx.keyed {
            self.duc_fifo.drain(now);
            // B10.5 (with --underrun on): a PTT transmission whose DUC FIFO is empty from the key on, or runs empty
            // while keyed, unkeys after the underrun time, arm kept, reason 3; waived with CW selected and break-in
            // clear (the keyer forms the RF, no DUC I&Q, B10.5b)
            let b5 = self.session.as_ref().and_then(|s| s.s.duc.as_ref()).and_then(|d| d.get(5).copied()).unwrap_or(0);
            let waived = b5 & 0x02 != 0 && b5 & 0x80 == 0;
            if self.cfg.underrun && self.tx.source == 1 && !waived && self.duc_fifo.fill() == 0 {
                let since = *self.underflow_since.get_or_insert(now);
                let limit = if self.provisional_ptim2() {
                    self.keyed_timeout_ms as u64 * MS // 0124: the KEYED_TIMEOUT in force
                } else {
                    crate::duc::UNDERRUN_US.min(self.keyed_timeout_ms as u64 * MS)
                };
                let len = now.saturating_sub(since); // a tick may come with an earlier time than the one that set it
                if len > limit {
                    self.rf.note(now, "underrun", len as u32);
                    self.logf("TX IQ underrun: unkey");
                    self.unkey(unkey::IQ_UNDERRUN, &mut out);
                    self.underflow_since = None;
                }
            } else {
                self.underflow_since = None;
            }
        } else {
            self.underflow_since = None;
            let d = self.duc_fifo.tick_unkeyed(now);
            self.count_n("duc_fifo_drop", d);
        }
        self.safety_tick(&mut out);
        let mut due: Vec<Tx> = Vec::new();
        self.scheduled.retain(|(t, p)| {
            if *t <= now {
                due.push(p.clone());
                false
            } else {
                true
            }
        });
        out.extend(due);
        let mut m = self.mgmt.take().expect("management state");
        m.tick(self, &mut out);
        self.put_mgmt(m);
        // the ATU's relay steps while its tune carrier is on (rf.log "atu_relay", the step number)
        if self.atu.cycle.is_some() && self.tx.keyed && self.tx.source == SRC_ATU && self.hw.tx_levels {
            while let Some((t, n)) = self.atu.next_relay {
                if now < t {
                    break;
                }
                self.rf.note(t, "atu_relay", n);
                self.atu.next_relay = Some((t + ATU_STEP_US, n + 1));
            }
        } else {
            self.atu.next_relay = None;
        }
        // ATU tune cycle (A3.9b item 6; 0047): ended by itself, or by the ATU tune time
        if let Some((start, end_at, _)) = self.atu.cycle {
            if self.tx.keyed && self.tx.source == SRC_ATU {
                let limit_at = start + self.atu.tune_time_us;
                if end_at.map_or(false, |t| now >= t && t < limit_at) {
                    self.unkey(unkey::ATU_ENDED, &mut out);
                } else if now >= limit_at {
                    self.tx.limit = limit::ATU_TIME;
                    self.logf("ATU tune time: unkey, tune failed (A3.9b)");
                    self.unkey(unkey::LIMIT, &mut out);
                }
            }
        }
        let Some(s) = self.session.as_ref() else { return out };
        // link down or below 100 Mbit/s during a session (B5.8): the session ends, unkey, disarm
        // LINK_DOWN (Table A3-1 event 8); the RX-side settings are kept for the last owner (B5.4)
        if self.link_mbit < 100 {
            self.logf("link below 100 Mbit/s: session ended");
            // LINK_STATUS is pushed on change (Table B8-2): the new speed and refusal reason 1, to the owner, before the
            // session ends and takes its register destination with it
            let ls = self.link_status();
            self.push(&[(reg::LINK_STATUS, ls)], &mut out);
            self.end_session(drop::LINK_DOWN, true, &mut out);
            return out;
        }
        // watchdog (B5.6): standby between 1000 and 1100 ms
        let wd_on = self.watchdog_state() & 2 != 0;
        if wd_on && now.saturating_sub(s.last_cc) > S {
            let age = now.saturating_sub(s.last_cc) as u32;
            self.rf.note(now, "standby", age); // rf.log: the age of the owner's last C&C packet (B5.6)
            self.logf("watchdog standby");
            self.end_session(drop::WATCHDOG, true, &mut out);
            return out;
        }
        // keyed timeout (B10.5)
        let hp_age = now.saturating_sub(s.last_hp);
        if self.tx.keyed && hp_age > self.keyed_timeout_ms as u64 * MS {
            self.rf.note(now, "keyed_timeout", hp_age as u32); // rf.log: the age of the last High Priority packet
            self.unkey(unkey::KEYED_TIMEOUT, &mut out);
        }
        // the maximum continuous TX time (Table A3-2; A3.4d: from the key, the hang delay included): UNKEY, arm kept
        let max_tx = self.limit_in_force(0) as u64 * MS;
        let keyed_for = self.session.as_ref().and_then(|s| s.keyed_at).map(|k| now.saturating_sub(k));
        if self.tx.keyed && max_tx > 0 && keyed_for.map_or(false, |d| d >= max_tx) {
            self.logf("maximum continuous TX time: unkey");
            self.tx.limit = limit::TX_TIME;
            self.unkey(unkey::LIMIT, &mut out);
        }
        let s = self.session.as_ref().unwrap();
        let owner = s.owner;
        // High Priority status: every 50 ms, every 1 ms while keyed, every 2 ms while keyed beside a DUC stream (B9.4;
        // 0152 (b1): the owner's DUC I&Q feeding the DUC, keyed by PTT, not CW the radio forms nor the tune carrier);
        // at a key the keyed period starts at once
        let beside = self.status_beside_duc(now);
        let keyed_period = if beside { 2 * MS } else { MS };
        if self.tx.keyed && s.next_status > now + keyed_period {
            self.session.as_mut().unwrap().next_status = now;
        }
        let s = self.session.as_ref().unwrap();
        if now >= s.next_status {
            let period = if self.tx.keyed { keyed_period } else { 50 * MS };
            // the next send from the last one's due time, not from this tick, so the host loop's tick does not
            // stretch the period (T-B9-01); after a stall of more than one period, from now (no burst)
            let due = self.session.as_ref().unwrap().next_status + period;
            self.session.as_mut().unwrap().next_status = if due <= now { now + period } else { due.min(now + period) };
            let mut p = vec![0u8; 60];
            let seq = self.next_seq(port::DDC_SPECIFIC);
            p[..4].copy_from_slice(&seq.to_be_bytes());
            // B9.2: PA forward and reverse power and the supply voltage, raw ADC words, always filled (HIS-11)
            let w = self.raw_words();
            p[14..16].copy_from_slice(&w[0].to_be_bytes());
            p[22..24].copy_from_slice(&w[1].to_be_bytes());
            p[49..51].copy_from_slice(&w[3].to_be_bytes());
            // B9.2 (0004): bytes 31-32 and 35-36, the DDC and the DUC buffer depth in samples from the firmware's own
            // buffers, big-endian, saturating (record status_fill bit 8): the model holds no DDC samples (each DDC0
            // packet is sent when due), so 31-32 stay 0; 35-36 the DUC FIFO's fill when the packet is built
            let duc_depth = self.duc_fifo.fill().min(u16::MAX as usize) as u16;
            p[35..37].copy_from_slice(&duc_depth.to_be_bytes());
            // B11.7: byte 30 bit [0] after a DDC0 packet lost without intent: the model loses none (0148: a wait for
            // the DUC's slack longer than one packet period is the reason 17 pause, a planned pause)
            out.push(Tx { src_port: port::DDC_SPECIFIC, dst: owner, data: p });
        }
        // DDC0 I&Q
        if self.session.is_some() {
            self.ddc0_setup_step(&mut out);
        }
        // 0148: the reason 17 pause ends when the DUC FIFO holds the 5 ms margin again, or when DDC0 is no longer
        // keyed beside a DUC stream (the unkey, the DUC stream's end)
        if self.ddc0_short {
            let fifo_us = self.duc_fifo.fill() as u64 * 1000 / crate::duc::SAMPLES_PER_MS;
            if !self.ddc0_keyed_beside(now) || fifo_us >= DDC0_SLOT_FIFO_US {
                self.set_ddc0_short(false, &mut out);
            }
        }
        if self.ddc0_reason() == 0 {
            let rate = self.ddc0_rate_in_force();
            let s = self.session.as_ref().unwrap();
            let period = 238 * 1_000_000 / (rate * 1000);
            let mut next = s.next_ddc.max(now.saturating_sub(100 * MS));
            // 0145: keyed beside a DUC stream (running here, so at a rate up to ddc0_keyed_max), a slot only while
            // the DUC FIFO holds at least 5 ms, one packet per slot; else the due packet waits. 0148: after one DDC0
            // packet period without a slot, the reason 17 pause (a planned pause: the numbers go on for the packets
            // not sent, no byte 30 bit [0], nothing in rx_lost or rx_late); a shorter wait loses nothing
            if self.ddc0_keyed_beside(now) {
                let fifo_us = self.duc_fifo.fill() as u64 * 1000 / crate::duc::SAMPLES_PER_MS;
                if fifo_us < DDC0_SLOT_FIFO_US {
                    if next <= now {
                        let since = *self.ddc0_wait_since.get_or_insert(next);
                        if now >= since + period {
                            self.session.as_mut().unwrap().next_ddc = next;
                            self.set_ddc0_short(true, &mut out);
                            self.logf(&format!("DDC0 waited {} us for the DUC's slack: FIFO {fifo_us} us", now - since));
                            return out;
                        }
                    }
                    self.session.as_mut().unwrap().next_ddc = next;
                    return out;
                }
                self.ddc0_wait_since = None;
            }
            let one_slot = self.ddc0_keyed_beside(now);
            let mut n = 0;
            while next <= now && n < 64 && !(one_slot && n >= 1) {
                let seq = self.next_seq(port::DDC0_IQ);
                let mut data = ddc_packet(seq);
                if let Some(n) = self.rx_counter {
                    // the model keeps every sample (B11.7: it discards none at a retune); its packets are whole at
                    // one rate, so a rate change always falls on a packet boundary (4211d99)
                    let step = (384 / rate.max(1)) as u32;
                    counter_samples(&mut data, n, step);
                    self.rx_counter = Some(n.wrapping_add(238 * step) & COUNTER_MASK);
                }
                out.push(Tx { src_port: port::DDC0_IQ, dst: owner, data });
                next += period;
                n += 1;
            }
            self.session.as_mut().unwrap().next_ddc = next;
        } else if matches!(self.ddc0_reason(), sr::KEYED_PAUSE | sr::SETUP_WAIT | sr::AHEAD_SHORT) {
            // 0142 item 1: a planned pause: the numbers (and the counter's samples) go on for the packets not sent, so
            // DDC0 resumes at the unkey with a skip by them, no byte 30 bit 0, nothing in rx_lost or rx_late
            // 0144: so too while a set-up waits for the safe state (reason 16), at the rate in force; 0148: and in
            // the reason 17 pause
            let rate = self.ddc0_rate_in_force();
            let s = self.session.as_ref().unwrap();
            let period = 238 * 1_000_000 / (rate.max(1) * 1000);
            let mut next = s.next_ddc.max(now.saturating_sub(100 * MS));
            while next <= now {
                self.next_seq(port::DDC0_IQ);
                if let Some(n) = self.rx_counter {
                    let step = (384 / rate.max(1)) as u32;
                    self.rx_counter = Some(n.wrapping_add(238 * step) & COUNTER_MASK);
                }
                next += period;
            }
            self.session.as_mut().unwrap().next_ddc = next;
        } else {
            self.session.as_mut().unwrap().next_ddc = now;
        }
        out
    }

    /// The management state, outside a management request or tick.
    /// Put the management state back after a request or tick, and apply what a start did meanwhile.
    fn put_mgmt(&mut self, m: Mgmt) {
        if std::mem::take(&mut self.setip_reset_due) {
            return self.put_mgmt_after_reset(m);
        }
        self.mgmt = Some(m);
        self.apply_c3_lost();
    }

    /// 0121 at a start: a Set IP store write still waiting is dropped, and the start uses the last stored address.
    fn put_mgmt_after_reset(&mut self, mut m: Mgmt) {
        if m.setip_pending.take().is_some() {
            self.addr = m.setip_stored.unwrap_or((self.cfg.ip, self.cfg.netmask));
        }
        self.mgmt = Some(m);
        self.apply_c3_lost();
    }
    /// A start with C-3 lost: the power limit of every band is 0 W (A1.6 "Lost"; 0072). The limits
    /// live in the management state, which a reset from inside a request finds taken out.
    fn apply_c3_lost(&mut self) {
        if self.c3_zero_due {
            if let Some(m) = self.mgmt.as_mut() {
                m.conf.band_limits = [0; 10];
                self.c3_zero_due = false;
            }
        }
    }
    pub fn mgmt(&self) -> &Mgmt {
        self.mgmt.as_ref().expect("management state")
    }
    /// The management state, for tests that set a stored item directly (e.g. a C-3 band limit).
    pub fn mgmt_mut(&mut self) -> &mut Mgmt {
        self.mgmt.as_mut().expect("management state")
    }

    /// Power lost, or a reset, outside this firmware (A1.8a item 3): after the installer's first erase
    /// the application area holds the stock image if all of it was written, else nothing valid; a
    /// stock image or an empty area stays as it is. True: this firmware does not start.
    pub fn not_this_firmware(&mut self) -> bool {
        let m = self.mgmt.as_mut().expect("management state");
        if let Some(i) = m.inst.as_ref() {
            if i.erased() {
                self.app = if i.complete() { App::Stock } else { App::Nothing };
                m.inst = None;
            }
        }
        self.app != App::Own
    }

    /// The firmware stops by itself (A3.6 "Unexpected stop of the firmware"): the commanded-reset word
    /// cleared, then the line where it can (`line` None: nothing reached the log), then a software reset.
    pub fn stop(&mut self, line: Option<&str>) {
        self.commanded = None;
        if let Some(l) = line {
            self.logf(l);
        }
        self.reset("software", None);
    }

    /// Simulated reset (RESTART, FACTORY_RESET, power cycle, processor watchdog reset).
    /// A reset: `reason` is the last entry before a commanded reset, named by the commanded-reset word
    /// (0068, 0078; None: not commanded), `cause` what the reset flags say (power-on, software, watchdog).
    pub fn reset(&mut self, cause: &str, reason: Option<&str>) {
        let mut out = Vec::new();
        self.reset_pending = false;
        self.fwd_reduce_held = false;
        self.plaus = [None; 5]; // judged from the first read after the start (Table A3-2)
        self.plaus_unread_since = None;
        self.meas_clear("reset"); // 0105: held in RAM only
        self.meas_set_since_reset = false;
        self.drop_arm(drop::MAINTENANCE, &mut out);
        if let Some(l) = reason {
            self.logf(l);
            self.commanded = self.log.last().map(|e| e.0);
        }
        // the start: the word is cleared at every start, and judged from what it held
        let word = self.commanded.take();
        let boot_lines = self.boot_choice();
        // the ring (A1.7 "Kept over a reset"; 0068): lost with the power; an entry that fails its
        // check and all after it are dropped, and the numbers continue from the last one kept
        let flags = self.next_flags.take().unwrap_or_else(|| vec![cause.to_string()]);
        let has = |f: &str| flags.iter().any(|x| x == f);
        let cause = ["watchdog", "software", "power-on", "brown-out", "pin"].into_iter().find(|c| has(c)).unwrap_or("unknown");
        // a power loss for the log and the counters (0068 addendum): power-on or brown-out among the
        // flags, whatever is named, or no flag at all
        let power_lost = has("power-on") || has("brown-out") || flags.is_empty();
        if power_lost {
            self.log.clear();
            self.log_corrupt = None;
            self.log_seq = 0;
        } else if let Some(n) = self.log_corrupt.take() {
            self.log.retain(|e| e.0 < n);
            self.log_seq = self.log.last().map_or(0, |e| e.0 + 1);
        }
        let kept = !power_lost && !self.log.is_empty();
        // A3.6 "Evidence at the next start" (0075, 0078): a software reset is commanded only if the word
        // names the last entry kept and that is a reason line. A processor watchdog reset gives its fault
        // WDT_RESET_AT_START at the start (below).
        let commanded = self.log.last().map_or(false, |e| word == Some(e.0) && reason_line(&e.2));
        let unexpected = cause == "software" && !power_lost && !commanded;
        // A3.5 "Counters": the resets per cause (fault entries and trips stay 0 in the model) are kept
        // over a reset without loss of power; every other counter starts at 0
        self.stats.retain(|k, _| !power_lost && (k.starts_with("reset_") || k.starts_with("fault_") || k == "trip_count"));
        if power_lost {
            self.faults = Default::default();
        } else {
            let inhibit = self.faults.inhibit;
            self.faults.reset_kept_counts(); // A3.5: class 2 is found again by the start-up check (safety_tick)
            // 0107 (a) item 2: a reset clears no inhibit; each is judged again from the first reading (the supply's
            // 2 s inside the range counted from it)
            self.faults.inhibit = inhibit;
        }
        self.atu.memory.clear(); // 0103: tuned states in RAM only: bypassed after a start
        self.atu.current = 0;
        (self.antenna, self.atu_mode, self.rx_side_host) = (1, 0, None); // 0099, 0100: the defaults at a start
        (self.preamp, self.fe_att, self.fe_att_pending) = (0, 0, None); // 0101: P-RF-5 defaults (off, first step)
        self.first_reading_due = true; // every start, with or without a power loss
        if !power_lost {
            self.count(&format!("reset_{cause}"));
        }
        self.drop_log.clear();
        self.duc_foreign_log.clear();
        self.reset_cause = match cause {
            "power-on" => 1,
            "software" => 2,
            "watchdog" => 3,
            "brown-out" => 4,
            "pin" => 5,
            _ => 0,
        };
        self.keyer.reset();
        self.atu.cycle = None;
        self.session = None;
        self.carried = None;
        self.last_owner = None;
        self.setup.clear();
        self.seq.clear();
        self.nonowner_seq = 0; // only a reset of the radio resets it (0051)
        self.scheduled.clear();
        self.old_owner_notice = None;
        self.cfg.boot_counter = self.cfg.boot_counter.wrapping_add(1);
        self.flash_event("program", STORE_BASE, 32); // the boot counter (A3.5), a record in the store
        self.token_n = 0;
        self.new_token();
        self.arm = ArmState { drop: drop::RESET, gen: self.arm.gen, ..Default::default() };
        self.tx = TxState::default();
        self.mode_class = 0;
        self.keyed_timeout_ms = 500;
        self.session_limits = [0; 4];
        self.update_in_progress = false;
        // the trace flags count from boot; 0127: the ATU latches keep their content over a reset without power loss
        let latches = if power_lost { [0; 3] } else { self.hw.atu_latches };
        self.hw = Hw { atu_latches: latches, ..Hw::default() };
        self.booted_at = self.now;
        self.resets += 1;
        // a reset from inside the management channel (a request, or a deadline of its tick, which
        // may lie before this tick's time after time.advance) resets the channel's state itself
        if let Some(m) = self.mgmt.as_mut() {
            m.on_reset(self.now);
        }
        // 0121: a reset while a Set IP store write waits starts with the last stored address (A1.6 C-1)
        match self.mgmt.take() {
            Some(m) => self.put_mgmt_after_reset(m),
            None => self.setip_reset_due = true, // from inside a request: done when the state is put back
        }
        self.logf(&format!("start after {cause}: log {}", if kept { "kept" } else { "lost" }));
        for l in boot_lines {
            self.logf(&l);
        }
        if unexpected {
            self.logf("start: unexpected stop");
        }
        self.rf_test = None; // 0125: a reset ends the test state (the outputs start at their safe levels)
        self.rf_latches_written = false; // 0127: until the next start (the latches keep their content)
        self.choose_mac(); // 0117: the CH394's MAC, or the fallback, at every start
        self.check_stored_set(); // 0120: the stored entries this build does not accept, at every start
        // A3.5: a processor watchdog reset seen at start-up is the fault WDT_RESET_AT_START, class 1 (T-A3-15,
        // T-A3-38); nothing is armed at a start, so the drop reason stays RESET
        if cause == "watchdog" {
            let mut o = Vec::new();
            self.enter_fault(crate::safety::code::WDT_RESET_AT_START, &mut o);
        }
        // A1.6 "C-3 at a start", "Lost" (0072): an unreadable C-3 record makes C-3 lost; while lost the
        // power limit of every band is 0 W and the other C-3 items take their built-in values,
        // logged once per start
        if std::mem::take(&mut self.c3_unreadable) {
            self.c3_lost = true;
        }
        if self.c3_lost {
            self.persistent_limits = [self.cfg.builtin_tx_time_ms, self.cfg.builtin_fwd_power_mw, self.cfg.builtin_swr_s2,
                                      self.cfg.builtin_pa_temp_t3_mc];
            self.c3_zero_due = true;
            self.apply_c3_lost();
            self.logf("config: C-3 lost, TX closed until rewritten");
        }
    }
}

/// The entries A1.7 lists as the reason before a commanded reset (0068; A3.6, 0075).
fn reason_line(l: &str) -> bool {
    ["restart: restart", "restart: factory-reset", "restart: update-abandoned", "restart: installer-abandoned",
     "restart: trial-unconfirmed"].contains(&l)
        || l.starts_with("restart: update-activated slot ")
        || l.starts_with("rollback commanded: ")
}

enum W {
    Answer(Vec<(u16, u32)>),
    Record,
    Reject(u32, u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CcKind {
    General,
    Ddc,
    Duc,
    Hp,
}
impl Settings {
    fn apply_kept(&mut self, kind: CcKind, d: &[u8]) {
        match kind {
            CcKind::General => {
                let g = General { raw: d.to_vec() };
                if g.wd_bit() {
                    self.wd_general_seen = true;
                }
                self.general_seen = true;
                self.general = Some(g);
            }
            CcKind::Ddc => self.ddc = Some(d.to_vec()),
            CcKind::Duc => self.duc = Some(d.to_vec()),
            CcKind::Hp => {}
        }
    }
    fn merge(&mut self, o: Settings) {
        if o.general.is_some() {
            self.general = o.general;
        }
        if o.wd_general_seen {
            self.wd_general_seen = true;
        }
        if o.general_seen {
            self.general_seen = true;
        }
        if o.ddc.is_some() {
            self.ddc = o.ddc;
        }
        if o.duc.is_some() {
            self.duc = o.duc;
        }
    }
}

/// A DDC0 packet (Table B6-1) with 238 zero samples: the model has no receiver.
/// rx.signal counter: 24-bit sample words.
pub const COUNTER_MASK: u32 = (1 << 24) - 1;

/// The 238 samples of a DDC0 packet as the counter signal from base-rate index n, `step` per sample: I = n + k step,
/// Q = 2^24 - 1 - I (24-bit, big-endian, from byte 16).
pub fn counter_samples(p: &mut [u8], n: u32, step: u32) {
    for k in 0..238u32 {
        let i = n.wrapping_add(k * step) & COUNTER_MASK;
        let q = COUNTER_MASK - i;
        let o = 16 + 6 * k as usize;
        p[o..o + 3].copy_from_slice(&i.to_be_bytes()[1..]);
        p[o + 3..o + 6].copy_from_slice(&q.to_be_bytes()[1..]);
    }
}

fn ddc_packet(seq: u32) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[..4].copy_from_slice(&seq.to_be_bytes());
    p[12..14].copy_from_slice(&24u16.to_be_bytes());
    p[14..16].copy_from_slice(&238u16.to_be_bytes());
    p
}
