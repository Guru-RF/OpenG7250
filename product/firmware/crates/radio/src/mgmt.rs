// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Radio end of the management channel (spec A1.4, A1.5, A1.10, Annex M), step 2: the read
//! commands `IDENTIFY`, `GET_STATS`, `GET_CHALLENGE`, `GET_CONFIG`, `GET_CALIBRATION`.
//!
//! Radio state kept here: the repeat cache (A1.4: last reply per host, 5 s, 4 hosts), one
//! challenge per host (A1.10: 4 hosts, 10 s, single use), the first-secret window (300 s of
//! network uptime while no secret is set), the source rules and reply caps (A1.10: own subnet
//! only except `IDENTIFY`, never a broadcast source; 20/s per source, 100/s in total, 50/s
//! `IDENTIFY`, 10/s `IDENTIFY` from outside the subnet), the authentication-failure limit (5 in
//! 10 s → status 34) and the counters of `GET_STATS`.
//!
//! Not yet: the write commands (step 4). Until then no secret can be set, so every
//! authenticated request fails with 33, and a command not built yet is answered with 56.

pub mod update;
pub mod write;

pub use update::{NoUpdate, Rollback, Updater};
pub use write::{Effect, Log, Reason};

use g7250_safety::logring;
use g7250_proto::mgmt::{self, auth, Command, Incoming, Status};
use g7250_proto::netcfg;
use g7250_proto::ratelimit::RateLimit;

type Addr = ([u8; 4], u16);

const HOSTS: usize = 4;
const REPEAT_MS: u64 = 5_000;
const CHALLENGE_MS: u64 = 10_000;
pub const FIRST_SECRET_WINDOW_MS: u64 = 300_000;
const AUTH_FAIL_WINDOW_MS: u64 = 10_000;
const AUTH_FAIL_LIMIT: u8 = 5;
/// A1.10 (spec 2faf8fb8): at least 16 addresses tracked for the failure limit.
const AUTH_FAIL_HOSTS: usize = 16;

/// `GET_STATS` counters (Table M-1: name, u64): first those of Table M-6 in its order, every one
/// also at 0 (0074), then this firmware's own.
///
/// Gaps read on the image's own clocks (gate 605 N1): `hp_gap_max_us`, `hp_gap_beside_us`,
/// `limits_gap_max_us`, `drdy_gap_max_us` and `wdg_gap_max_ms` time stretches that can span a
/// sleep (the executor's WFE, between interrupts). On the emulator a read after a wake lags true
/// time by at most min(the wait, the instructions since the wake over its MIPS), in the short
/// direction, until its next sync. So a gap that spans a wait can read short by up to that
/// bound there: a row judging one of these on the emulator reads it on virtual time (hw.pcgap)
/// or allows the bound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub mgmt_requests: u64,
    pub mgmt_replies: u64,
    pub mgmt_dropped_not_request: u64,
    pub mgmt_dropped_source: u64,
    pub mgmt_dropped_rate: u64,
    pub mgmt_repeats: u64,
    pub mgmt_auth_failures: u64,
    /// Requests answered with status 32 (Table M-6; 0080).
    pub mg_auth_required: u64,
    pub discovery_answered: u64,
    pub discovery_dropped_rate: u64,
    pub discovery_from_port_1024: u64,
    pub set_ip_ignored: u64,
    /// DUC-specific packets with a hang delay above 2000 ms or a keyer speed above 60 wpm
    /// (Table B10-1, B10.5a item 1; names fixed by 0046).
    pub cw_hang_clamped: u64,
    pub cw_speed_clamped: u64,
    /// Level-1 takeovers since start (A2.4).
    pub takeovers: u64,
    /// The longest net-loop pass that handled a P2 packet since start, µs (0054 margin).
    pub net_busy_pass_max_us: u64,
    /// The longest net-loop pass that goes on to the idle sleep since start, µs, from its start to
    /// that sleep, the console's load line included: how long a 1027 packet arriving meanwhile
    /// waits for its read (0054). Such a pass handled nothing in the main receive step
    /// (`handled` false), but may have read and handled 1027 packets in read_hp, which counts
    /// here too (conservative for 0054; fw-m2's I1 on 3d0414fa). Passes that leave by `continue`
    /// before the measurement (recover_chip after a CH394 reset, relink, a reconfiguration) are
    /// not measured (fw-m2's I2).
    pub idle_pass_max_us: u64,
    /// The longest stretch between two checks of port 1027 while a session runs with no DUC
    /// stream, µs (B2.3 "High Priority bursts": under 2 ms; 0054; session::GapMeter). On the
    /// emulator, read on virtual time or with the wake lag allowed ([`Stats`]; gate 605 N1).
    pub hp_gap_max_us: u64,
    /// The same, for stretches that end beside a DUC stream, µs (`GET_STATS` and load line name
    /// `hp_gap_beside_us`; B2.3 "Beside a DUC stream": under 10 ms; 4358a9a0, 0143;
    /// session::GapMeter::duc_max_us). On the emulator, as `hp_gap_max_us` ([`Stats`]).
    pub hp_gap_duc_max_us: u64,
    /// The CH394's polls that took g7250_ch394::LONG_POLL_READS (50) reads or more since start,
    /// `Stuck` included (the driver's `long_polls`): a chip-side stall, told apart from CPU load
    /// (keyed 48's P3, openg7250's go). On the load line's end only, not in `GET_STATS` (no room,
    /// [`STATS_ROOM_FREE`]).
    pub chip_long_polls: u64,
    /// Kept SPI6 DMA transfers stopped at their bound since start (`ddc::dma_overdue`; net.rs
    /// CsDevice): a transfer that never ended, taken as an SPI error instead of a hang (emu's
    /// b609d; openg7250's go). On the load line's end only, as `chip_long_polls`.
    pub spi_dma_stuck: u64,
    /// The longest gap between two limits steps while armed or keyed since the last load line,
    /// us (telemetry::LimitsGap; gate on the net-task sections). On the load line's end only, as
    /// `limits_gap_max_us`; not in GET_STATS (Table M-6 at its cap). On TIM6; on the emulator,
    /// read on virtual time or with the wake lag allowed ([`Stats`]; gate 605 N1).
    pub limits_gap_max_us: u64,
    /// Datagrams not sent because the previous send on their socket was still in its ARP
    /// (dropped, not queued; 0054).
    pub net_send_dropped: u64,
    /// Link-local addresses used without a complete RFC 3927 probe (A1.11; 0057).
    pub ll_unprobed: u64,
    /// Microseconds from the boot stage's start to the first TX path check (A3.6b; 0066
    /// addendum: at most 100 ms).
    pub tx_check_first_us: u64,
    /// A3.5 "Counters" since power-on, over resets: entries of SWR_REPEATED, PA_OVERTEMP,
    /// WDT_RESET_AT_START; resets by cause (pin, software, independent watchdog, window watchdog,
    /// low-power).
    pub fault_entries: [u64; 3],
    pub resets: [u64; 5],
    /// The last whole second, per task (net, tx_path, watchdog, console, main): wakes and busy
    /// microseconds (idle analysis; emulator time.advance).
    pub wakes_per_s: [u64; LOADS],
    pub busy_us_per_s: [u64; LOADS],
    /// Console bytes dropped because the console's ring was full (the console never blocks).
    pub console_dropped: u64,
    /// The longest time between two DRDY services of one run since power-on, µs
    /// (ddc::DrdyWatch::gap_max_us; openg7250's go, 11 Dec): less the DRDY period, the most a
    /// service was held off. 0 while the reader never ran. On the emulator, read on virtual time
    /// or with the wake lag allowed ([`Stats`]; gate 605 N1).
    pub drdy_gap_max_us: u64,
    /// The longest time between two refreshes of the MCU watchdog (IWDG) since start, ms: the
    /// watchdog task's period (250 ms) when nothing starves it; near the IWDG's 2000 ms means a
    /// task held the executor (emu's 0142 runs; openg7250's go, 15 Dec). Every refresh counts:
    /// the watchdog task's and the flash wait loop's (g7250_safety::wdg_gap), so flash work shows
    /// only its unfed stretch (past the give-up), not the whole step. On the DWT cycle counter
    /// (g7250_safety::wdg_gap), which on the Cortex-M7 may stop in sleep while the core clock is
    /// gated: on the radio a gap the core slept through can read short by the time it slept,
    /// so this row is a lower bound there, not the gap. On the emulator, read on virtual time or
    /// with the wake lag allowed ([`Stats`]; gate 605 N1).
    pub wdg_gap_max_ms: u64,
    /// High Priority packets read from port 1027, from any source, before the owner check
    /// (B2.3; 0058).
    pub hp_rx: u64,
    /// The longest time of each step of a net-loop pass since start, us ([`STEP_NAMES`]).
    pub steps: [u64; STEPS],
    /// The net loop's own rates over the last whole second ([`PASS_NAMES`]): how often the loop,
    /// its checks of 1027 and 1029 and the DDC0 slot ran, the DDC0 packets sent, and the time the
    /// tick, the management requests and the DUC I&Q datagrams took (emu's T-B10-55 run on
    /// 1c2f46b2: the step maxima alone could not say how often a slot came; openg7250's go, 15 Dec).
    pub pass_per_s: [u64; PASSES],
    /// Table M-6 (0074) counters not kept above. Management requests above a total reply cap
    /// (`IDENTIFY` in all, or from outside the subnet), dropped.
    pub mgmt_dropped_cap: u64,
    /// General packets on port 1024 at level 2: 0 in this version (no level 2).
    pub gen1024_ignored: u64,
    /// Non-owner `CAP_REQUEST`s above the answer limit (B4.4 item 3); rejected register writes
    /// above the `NOT_OWNER` limit; register packets from a non-owner with source port 7250 (B8.5).
    pub cap_rate_drop: u64,
    pub notowner_drop: u64,
    pub reg7250_drop: u64,
    /// ICMP port unreachable for the owner's port (B11.10; [`Server::port_unreachable`]).
    pub icmp_unreach: u64,
    /// Not counted yet by this firmware (always 0): the numbered mode of port 1027 (B11.6a),
    /// sequence gaps (B11.6).
    pub hp_stale: u64,
    pub hp_resync: u64,
    pub hp_release: u64,
    /// The short C&C packets already in `drop_port[1..4]` (B11.3; `set_short_drops`).
    pub short_seen: [u64; 4],
    /// The packets from outside the subnet already in `drop_port[0..6]` (B11.15;
    /// `set_subnet_drops`).
    pub subnet_seen: [u64; 6],
    pub gap_1027: u64,
    pub gap_1029: u64,
    /// DUC I&Q discarded (B10.7): from another source or with no session; from the owner while
    /// record `tx` bit 1 or 4 is 0. Received while keyed in CW; samples dropped from the FIFO.
    pub duc_foreign: u64,
    pub duc_not_tx: u64,
    pub duc_cw_drop: u64,
    pub duc_fifo_drop: u64,
    /// DDC0 packets skipped by B11.7's loss rule, counted or estimated (byte 30 bit [0]); late
    /// services of the sample-ready signal (HIS 80 F4-Q6). Decision 0130.
    pub rx_lost: u64,
    pub rx_late: u64,
    /// Packets discarded per receiving port of Table B2-1 ([`DROP_PORTS`]).
    pub drop_port: [u64; 7],
    /// `TRIP_COUNT` (A3.5).
    pub trip_count: u64,
}

/// The ports of the `drop_<port>` counters, in the order of Table M-6.
pub const DROP_PORTS: [u16; 7] = [1024, 1025, 1026, 1027, 1029, 7250, 7251];
/// The fault codes of the `fault_<code>` counters (Table B8-3), in the order of Table M-6, and the
/// index into [`Stats::fault_entries`] of the three kept over resets (A3.5 "Counters"); the
/// others are not kept yet (always 0).
const FAULT_NAMES: [(&[u8], Option<usize>); 8] = [
    (b"fault_2", Some(0)),
    (b"fault_3", Some(1)),
    (b"fault_9", None),
    (b"fault_10", None),
    (b"fault_16", None),
    (b"fault_17", Some(2)),
    (b"fault_18", None),
    (b"fault_19", None),
];

/// This firmware's own `GET_STATS` names, after Table M-6, in this order: the 1027 read gap first
/// (0054). With Table M-6 they leave at least [`STATS_ROOM_FREE`] bytes of the reply free, so all
/// are in every reply and a new Table M-6 name fails a test instead of pushing one out.
pub const OWN_NAMES: [&[u8]; 16] = [
    b"hp_gap_max_us",
    // The stretch beside a DUC stream (Stats::hp_gap_duc_max_us); 16 characters, A1.4's limit.
    b"hp_gap_beside_us",
    b"mgmt_requests",
    b"mgmt_replies",
    b"mg_drop_source",
    b"mgmt_repeats",
    b"mg_auth_failures",
    b"disc_answered",
    b"busy_pass_max_us",
    b"idle_pass_max_us",
    b"net_send_dropped",
    b"tx_check_1st_us",
    b"resets_low_power",
    b"console_dropped",
    b"drdy_gap_max_us",
    b"wdg_gap_max_ms",
];

/// The least room `GET_STATS` leaves free in A1.4's reply of 1400 bytes (openg7250, 10 Dec: 100;
/// 75 since hp_gap_beside_us, openg7250's (A) on the 1027 gap beside a DUC stream, 16 Dec).
pub const STATS_ROOM_FREE: usize = 75;

/// The per-second loads of the tasks (wakes, busy us), on the console's load line
/// ([`LoadReport`]) with the step maxima; no longer in `GET_STATS` (the reply had no room).
pub const LOAD_NAMES: [&[u8]; 2 * LOADS] = [
    b"wake_net_ps",
    b"wake_txpath_ps",
    b"wake_wdog_ps",
    b"wake_console_ps",
    b"wake_main_ps",
    b"wake_exti_ps",
    b"busy_net_us_ps",
    b"busy_txpath_usps",
    b"busy_wdog_us_ps",
    b"busy_cons_us_ps",
    b"busy_main_us_ps",
    b"busy_exti_us_ps",
];
/// The per-second loads on the load line: the five tasks, then EXTI15_10 (the DRDY service and
/// the CH394 INT# on one vector: its entries and its time; openg7250's P0 on emu's keyed 48 run).
pub const LOADS: usize = 6;

/// The net loop's own per-second figures on the console's load line ([`Stats::pass_per_s`]), after
/// [`LOAD_NAMES`]: passes, checks (read_hp), DDC0 slots, DDC0 packets sent, the busy
/// microseconds of the tick, the management requests and the DUC I&Q datagrams, then the push's
/// time under the DUC lock (the payload's copy; interrupts on since M2', a thread-mode lock): the
/// sum in the second and the longest one (openg7250 on emu's tr15), then the
/// bytes over SPI6 to and from the CH394 (its wire time at SPI_HZ), the keyed 1 ms status
/// packets' time and the passes' own time (keyed 48's P4-b, openg7250's go: whether 16 MHz
/// carries a full DUC stream beside DDC0 and the 1 ms status), then the DRDY services (keyed 48's
/// M3: against wake_exti_ps, the entries, and the DRDY rate, the edges), then the window, us, the
/// counts cover (the main task's roll is late by up to a long net pass; gate on emu's T-B10-58
/// run on 943d0290). Not in `GET_STATS`: the reply has no room ([`STATS_ROOM_FREE`]).
pub const PASSES: usize = 15;
pub const PASS_NAMES: [&[u8]; PASSES] = [
    b"passes_ps",
    b"checks_ps",
    b"ddc0_slots_ps",
    b"ddc0_sent_ps",
    b"tick_us_ps",
    b"mgmt_us_ps",
    b"duc_iq_us_ps",
    b"duc_lock_us_ps",
    b"duc_lock_max_us",
    b"spi_bytes_ps",
    b"status_keyed_us_ps",
    b"pass_us_ps",
    b"drdy_serves_ps",
    b"window_us",
    b"drdy_shed_ps",
];

/// The console's load line: every step maximum ([`STEP_NAMES`]), every per-second load
/// ([`LOAD_NAMES`]) and the net loop's own per-second figures ([`PASS_NAMES`]) as `name=value`, after "load". The net task prints it once at start, then
/// every [`LOAD_REPORT_MS`], every [`LOAD_REPORT_STREAMING_MS`] while DDC0 streams
/// ([`load_report_due`]), and at every roll while keyed and the first after ([`KeyedLines`]); these values were in `GET_STATS` up to fw/v2-m1 d1b59d7d.
pub struct LoadReport<'a>(pub &'a Stats);

/// The load line's period, ms, while DDC0 does not stream.
pub const LOAD_REPORT_MS: u64 = 60_000;

/// The load line's period while DDC0 streams, ms: short enough that a trial stream of 15 s shows
/// the net task's busy time (busy_net_us_ps) on the console (openg7250, 12 Dec).
pub const LOAD_REPORT_STREAMING_MS: u64 = 10_000;

/// A busy pass (one that handled a P2 datagram) goes on to the loop's tail at most this often, ms:
/// the GET_STATS copy, the load line, the management socket 7251, the chip's interrupt flags and
/// the link check. Without it a stream that keeps every pass busy (DUC I&Q on 1029, DDC0 first)
/// left management requests unread for its whole length and the load line unprinted (emu's
/// T-B10-55 run on 1c2f46b2: requests from 31.59 to 45.00 s never read).
pub const BUSY_TAIL_MS: u64 = 10;

/// The net task's busy microseconds of a window `window_us` long as a rate per second
/// (busy_net_us_ps; keyed 48's P4-c): `busy_us` scaled to 1 s, never above 1 000 000. The
/// window is the time between two rolls, a little over or under 1 s when a pass delays the roll;
/// with none known yet (the first roll, `window_us` under 1 ms) the sum itself, capped. 32-bit
/// arithmetic only (no __aeabi_uldivmod): the window in whole ms, which at about 1 s is within
/// 0.1 %; a window over about 4.29 s (a stalled roll) reads low, never high.
pub fn busy_per_s(busy_us: u32, window_us: u32) -> u32 {
    let window_ms = window_us / 1000;
    if window_ms == 0 {
        return busy_us.min(1_000_000);
    }
    (busy_us.min(window_us).min(u32::MAX / 1000) * 1000 / window_ms).min(1_000_000)
}

/// Whether a busy pass goes on to the loop's tail at `now_ms` ([`BUSY_TAIL_MS`] after the last
/// busy pass that did, or at once when none has).
pub fn busy_tail_due(last_ms: Option<u64>, now_ms: u64) -> bool {
    last_ms.is_none_or(|t| now_ms >= t.saturating_add(BUSY_TAIL_MS))
}

/// Whether the load line is due at `now_ms`: at once when none was printed yet (`last_ms`
/// None), then one period after the last, the streaming period while DDC0 streams. The period is
/// taken at each check, so a stream that starts within a 60 s period gets its line within 10 s.
pub fn load_report_due(last_ms: Option<u64>, now_ms: u64, streaming: bool) -> bool {
    let period = if streaming { LOAD_REPORT_STREAMING_MS } else { LOAD_REPORT_MS };
    last_ms.is_none_or(|t| now_ms >= t.saturating_add(period))
}

/// The load line while keyed (openg7250's (b'), for keyed 48: the 10 s and 60 s periods caught a
/// keyed second only by chance): one line at each roll of the per-second counts whose window
/// saw the radio transmitting, so every keyed second and the first roll after the unkey get a
/// line, each with its own `window_us`. Never two for one roll. The net task asks at every tail
/// of its loop ([`BUSY_TAIL_MS`] apart at most while passes are busy) and prints when
/// [`KeyedLines::due`] or [`load_report_due`] says so, then calls [`KeyedLines::printed`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyedLines {
    /// The roll count at the last line.
    roll: u32,
    /// Transmitting seen at a tail since the last line.
    keyed: bool,
}

impl KeyedLines {
    pub const fn new() -> Self {
        Self { roll: 0, keyed: false }
    }

    /// At a tail: whether the radio transmits now, and the roll count (wakes::rolls). True: a
    /// roll came since the radio was first seen transmitting (since the last line, or the last
    /// unkeyed tail before the key), so the window that roll closed saw the key.
    pub fn due(&mut self, transmitting: bool, roll: u32) -> bool {
        // Unkeyed since the last line: follow the rolls, so a key gets no line for a window
        // that ended before it.
        if !self.keyed {
            self.roll = roll;
        }
        self.keyed |= transmitting;
        self.keyed && roll != self.roll
    }

    /// A load line was printed (by either rule) at `roll`, with the radio transmitting or not.
    pub fn printed(&mut self, transmitting: bool, roll: u32) {
        self.roll = roll;
        self.keyed = transmitting;
    }
}

impl core::fmt::Display for LoadReport<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.write_part(f, 0, LOAD_FIELDS)
    }
}

/// The load line's `name=value` fields after "load": the step maxima, the per-second loads, the
/// net loop's per-second figures, then the five counts of [`LOAD_TAIL_NAMES`].
pub const LOAD_FIELDS: usize = STEPS + LOAD_NAMES.len() + PASSES + LOAD_TAIL_NAMES.len();

/// The line's last four fields: the two 1027 gaps, each against its bound (2 ms; 10 ms beside a
/// DUC stream); the CH394's long polls since start (P3; a count, not a rate); the kept SPI6
/// transfers stopped at their bound since start (a count, not a rate).
pub const LOAD_TAIL_NAMES: [&[u8]; 5] = [b"hp_gap_max_us", b"hp_gap_beside_us", b"chip_long_polls", b"spi_dma_stuck", b"limits_gap_max_us"];

/// Fields per part when the net task formats the load line in parts with a check of 1027 and 1029
/// between them, keyed beside a DUC stream (0152 (a); emu's count on 660a2a4e: a 1029 datagram
/// dropped 2.5 ms after the keyed line printed in one stretch). The line is the same bytes.
pub const LOAD_PART_FIELDS: usize = 12;

/// The longest load line with its "net: ", bytes (every value at u64::MAX; a host test pins it):
/// the net task's buffer for the line formatted in parts.
pub const LOAD_LINE_MAX: usize = 1830;

impl LoadReport<'_> {
    /// Field `i` of [`LOAD_FIELDS`]: its name and value.
    fn field(&self, i: usize) -> (&'static [u8], u64) {
        let s = self.0;
        let tail = [s.hp_gap_max_us, s.hp_gap_duc_max_us, s.chip_long_polls, s.spi_dma_stuck, s.limits_gap_max_us];
        let (l, p) = (STEPS + LOAD_NAMES.len(), STEPS + LOAD_NAMES.len() + PASSES);
        if i < STEPS {
            (STEP_NAMES[i], s.steps[i])
        } else if i < l {
            let j = i - STEPS;
            (LOAD_NAMES[j], if j < LOADS { s.wakes_per_s[j] } else { s.busy_us_per_s[j - LOADS] })
        } else if i < p {
            (PASS_NAMES[i - l], s.pass_per_s[i - l])
        } else {
            (LOAD_TAIL_NAMES[i - p], tail[i - p])
        }
    }

    /// Fields `from..to` of the line (`to` at most [`LOAD_FIELDS`]), each as " name=value", after
    /// "load" when `from` is 0: the parts in turn make the whole line, byte for byte.
    pub fn write_part(&self, w: &mut impl core::fmt::Write, from: usize, to: usize) -> core::fmt::Result {
        if from == 0 {
            w.write_str("load")?;
        }
        for i in from..to.min(LOAD_FIELDS) {
            let (n, v) = self.field(i);
            write!(w, " {}={}", core::str::from_utf8(n).unwrap_or("?"), v)?;
        }
        Ok(())
    }
}

/// The step maxima that rose since the last load line, printed once just before a deliberate
/// restart (emu on T-A1-94, 3683aa56: an UPDATE_BLOCK whose erase ended after the give-up took
/// 8.1 s, and the restart came before the next load line, so no line showed it). Only a rise of
/// at least [`RISEN_MIN_US`], at most [`RISEN_MAX`] names, then "+N more": the line is at most
/// 270 bytes (values up to 10 digits), about 24 ms of the console at 115200 baud, which the commanded reset's flush
/// adds before the reset (T-A1-94: the restart within 100 ms after the reply). `None` when no
/// step rose so far. The line ends with `wdg_gap_max_ms`, so that the IWDG's longest unfed
/// stretch over a step that ends in a restart is seen too (emu via openg7250: no row read it
/// around T-A1-15, T-A1-85 and T-A1-94's long steps); it is not a load-line field (gate's O1
/// bound is the load line's).
pub struct RisenSteps<'a> {
    pub now: &'a [u64; STEPS],
    pub printed: &'a [u64; STEPS],
    /// The longest time between two refreshes of the IWDG so far, ms (Stats::wdg_gap_max_ms).
    pub wdg_gap_max_ms: u64,
}

/// A rise below this, us, is left to the next start's load lines.
pub const RISEN_MIN_US: u64 = 10_000;
/// The most names on the line.
pub const RISEN_MAX: usize = 6;

impl RisenSteps<'_> {
    fn risen(&self, i: usize) -> bool {
        self.now[i] >= self.printed[i].saturating_add(RISEN_MIN_US)
    }
    /// The line, or `None` when no step rose by [`RISEN_MIN_US`].
    pub fn line(&self) -> Option<&Self> {
        (0..STEPS).any(|i| self.risen(i)).then_some(self)
    }
}

impl core::fmt::Display for RisenSteps<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("steps risen since the last load line:")?;
        let mut k = 0;
        for i in 0..STEPS {
            if !self.risen(i) {
                continue;
            }
            if k < RISEN_MAX {
                write!(f, " {}={}", core::str::from_utf8(STEP_NAMES[i]).unwrap_or("?"), self.now[i])?;
            }
            k += 1;
        }
        if k > RISEN_MAX {
            write!(f, " +{} more", k - RISEN_MAX)?;
        }
        write!(f, " wdg_gap_max_ms={}", self.wdg_gap_max_ms)
    }
}

/// Steps of the net loop timed for the console's load line (`step_<name>_us`, [`LoadReport`]):
/// the loop's tick, the DHCP client, one datagram (read and handled) of each P2 socket,
/// discovery, management, and inside the P2 handler the session events and the slowest single
/// register-packet send; then the tick's sends (P2::tick_sends, a stretch of its own) and a
/// management request's handling alone (Server::handle, without the receive, effects and reply);
/// then the DDC0 slot (P2::ddc0_slot, a frame write included) and one part of the record's
/// catch-up (P2::record_catch_up), which had none (emu's prove55 run on 1c2f46b2: a 53 ms busy
/// pass that the step maxima did not explain); then the tick's key path part and its DUC and
/// limits part (P2::tick_key, P2::tick_limits; emu's prove run on 3e99a61f: the tick up to 1983 us
/// as one stretch); then a DUC I&Q datagram's handling alone (P2::duc_iq: the owner and gap
/// checks, the packet's power, the FIFO push), apart from its SPI read (`step_duc_iq_us` since
/// proposal item 4a on emu's prove run on 3e99a61f, keyed 1.74 ms a packet), and the keyed status
/// packet sent between the entries of a pass (P2::status_keyed).
pub const STEPS: usize = 19;
pub const STEP_NAMES: [&[u8]; STEPS] = [
    b"step_tick_us",
    b"step_dhcp_us",
    b"step_hp_us",
    b"step_ddc_us",
    b"step_duc_us",
    b"step_duc_iq_us",
    b"step_reg_us",
    b"step_disc_us",
    b"step_mgmt_us",
    b"step_events_us",
    b"step_send_us",
    b"step_ticksnd_us",
    b"step_mghandle_us",
    b"step_slot_us",
    b"step_catchup_us",
    b"step_tickkey_us",
    b"step_ticklim_us",
    b"step_ducproc_us",
    b"step_stkeyed_us",
];

/// The index of the DDC0 slot in [`STEP_NAMES`].
pub const STEP_SLOT: usize = 13;
/// The index of the record's catch-up in [`STEP_NAMES`].
pub const STEP_CATCHUP: usize = 14;
/// The index of the tick's key path part in [`STEP_NAMES`].
pub const STEP_TICK_KEY: usize = 15;
/// The index of the tick's DUC and limits part in [`STEP_NAMES`].
pub const STEP_TICK_LIMITS: usize = 16;
/// The index of a DUC I&Q datagram's handling in [`STEP_NAMES`] (its SPI read is step 5).
pub const STEP_DUC_HANDLE: usize = 17;
/// The index of the keyed status packet between the entries of a pass in [`STEP_NAMES`].
pub const STEP_STATUS_KEYED: usize = 18;

/// A pass longer than this is shown on the console with its parts ([`LongPass`]), µs.
pub const LONG_PASS_US: u64 = 10_000;

/// Which end of a pass [`LongPass::end`] saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassKind {
    /// A pass that handled a P2 datagram, to `if handled` (GET_STATS busy_pass_max_us).
    Busy,
    /// The loop's tail, from its start to the idle measurement (idle_pass_max_us).
    Tail,
    /// A General packet on port 1024, to the check after it.
    General,
}

/// The time of each step within one pass, for a console line when a pass is long (emu's prove55
/// run on 1c2f46b2: busy_pass_max_us 53393, not explained by the step maxima). The net loop adds
/// every timed step's time ([`LongPass::add`]) and ends the pass at its measured end
/// ([`LongPass::end`]); a pass over [`LONG_PASS_US`] that is the longest so far gives a
/// [`LongPassLine`], so the console gets one line per new maximum, never one per pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LongPass {
    parts: [u64; STEPS],
    counts: [u32; STEPS],
    max_us: u64,
}

/// One long pass: its kind, its length and its parts (µs), and the time no step covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongPassLine {
    pub kind: PassKind,
    pub total_us: u64,
    pub parts: [u64; STEPS],
    pub counts: [u32; STEPS],
    pub other_us: u64,
}

impl LongPass {
    pub const fn new() -> Self {
        Self { parts: [0; STEPS], counts: [0; STEPS], max_us: 0 }
    }

    /// A pass starts: the parts of the last one are dropped (a pass that ended by `continue`
    /// elsewhere is not reported).
    pub fn begin(&mut self) {
        self.parts = [0; STEPS];
        self.counts = [0; STEPS];
    }

    /// Step `i` took `us` in this pass.
    pub fn add(&mut self, i: usize, us: u64) {
        if let (Some(p), Some(c)) = (self.parts.get_mut(i), self.counts.get_mut(i)) {
            *p = p.saturating_add(us);
            *c = c.saturating_add(1);
        }
    }

    /// The pass ends, `total_us` long: its line if it is over [`LONG_PASS_US`] and longer than
    /// every pass reported before. The parts are kept until the next [`LongPass::begin`] (a busy
    /// pass that goes on to the loop's tail begins again at the tail's start).
    pub fn end(&mut self, kind: PassKind, total_us: u64) -> Option<LongPassLine> {
        if total_us <= LONG_PASS_US || total_us <= self.max_us {
            return None;
        }
        self.max_us = total_us;
        let covered = self.parts.iter().fold(0u64, |a, &p| a.saturating_add(p));
        Some(LongPassLine { kind, total_us, parts: self.parts, counts: self.counts, other_us: total_us.saturating_sub(covered) })
    }
}

impl core::fmt::Display for LongPassLine {
    /// "long pass busy 53393 us: tick=1913 slot=12000x6 ... other=..." (steps with no time this
    /// pass left out; xN where a step ran more than once).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let kind = match self.kind {
            PassKind::Busy => "busy",
            PassKind::Tail => "tail",
            PassKind::General => "general",
        };
        write!(f, "long pass {} {} us:", kind, self.total_us)?;
        for ((n, &us), &c) in STEP_NAMES.iter().zip(&self.parts).zip(&self.counts) {
            if c == 0 {
                continue;
            }
            let name = core::str::from_utf8(n).unwrap_or("?");
            let name = name.strip_prefix("step_").and_then(|n| n.strip_suffix("_us")).unwrap_or(name);
            write!(f, " {}={}", name, us)?;
            if c > 1 {
                write!(f, "x{}", c)?;
            }
        }
        write!(f, " other={}", self.other_us)
    }
}

/// B11.1: the reason of discarded packets is logged at most once per second per port and reason
/// (0074). One slot per (port, reason); [`DropReasons::step`] takes that reason's running count
/// and says how many are new since the slot last logged, when a line is due.
pub struct DropReasons<const N: usize> {
    logged: [u64; N],
    at_ms: [Option<u64>; N],
}

impl<const N: usize> Default for DropReasons<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> DropReasons<N> {
    /// A line per (port, reason) at most this often, ms.
    pub const EVERY_MS: u64 = 1000;

    pub const fn new() -> Self {
        DropReasons { logged: [0; N], at_ms: [None; N] }
    }

    /// Slot `i` with its running count `count` at `now`: `Some(n)`, the discards since its last
    /// line, if there are any and no line of that slot came in the last second; else `None` (they
    /// go into the next line).
    pub fn step(&mut self, i: usize, count: u64, now: u64) -> Option<u64> {
        if count <= self.logged[i] || self.at_ms[i].is_some_and(|t| now.saturating_sub(t) < Self::EVERY_MS) {
            return None;
        }
        let n = count - self.logged[i];
        self.logged[i] = count;
        self.at_ms[i] = Some(now);
        Some(n)
    }
}

impl Stats {
    /// The B11.6a counters of the key path's order filter into Table M-6 (0078): `hp_stale`,
    /// `hp_resync`, `hp_release`; a stale packet is also a discard on its port, so `drop_1027`
    /// (B11.1) holds them too. Returns how many resynchronisations are new since the last copy,
    /// each to be logged (A1.7).
    pub fn set_hp_order(&mut self, stale: u64, resync: u64, release: u64) -> u64 {
        let new_resyncs = resync.saturating_sub(self.hp_resync);
        self.drop_port[3] = self.drop_port[3].saturating_sub(self.hp_stale).saturating_add(stale);
        (self.hp_stale, self.hp_resync, self.hp_release) = (stale, resync, release);
        new_resyncs
    }

    /// Short C&C packets per port (B11.3; `Session::short_by_port`, in the order 1024-1027): each
    /// is a discard on its port, so `drop_1025`, `drop_1026` and `drop_1027` hold them as well
    /// (B11.1; 0078). As `set_hp_order`, a delta: the other discards of those ports stay.
    /// `drop_1024`'s share is added where the board sets `drop_1024` from its own counts.
    pub fn set_short_drops(&mut self, short: [u64; 4]) {
        for i in 1..4 {
            self.drop_port[i] = self.drop_port[i] - self.short_seen[i] + short[i];
        }
        self.short_seen = short;
    }

    /// Packets from outside the subnet per port (B11.15; `session::OwnSubnet::outside`, in the
    /// order 1024, 1025, 1026, 1027, 1029, 7250): each is a discard on its port, so `drop_<port>`
    /// holds it as well (B11.1). A delta, as `set_short_drops`: call after the board has set the
    /// ports it sets whole (`drop_1024`, `drop_1029`, `drop_7250`) and after `set_short_drops`.
    pub fn set_subnet_drops(&mut self, outside: [u64; 6], whole: [bool; 6]) {
        for i in 0..6 {
            let seen = if whole[i] { 0 } else { self.subnet_seen[i] };
            self.drop_port[i] = self.drop_port[i] - seen + outside[i];
        }
        self.subnet_seen = outside;
    }

    /// The names and values of Table M-6, in its order (0074; 48 names, 0080, 0130).
    pub fn table_m6(&self) -> [(&'static [u8], u64); 48] {
        let d = &self.drop_port;
        let f = |i: usize| FAULT_NAMES[i].1.map_or(0, |k| self.fault_entries[k]);
        [
            (b"mg_not_request", self.mgmt_dropped_not_request),
            (b"mg_rate_drop", self.mgmt_dropped_rate),
            (b"mg_cap_drop", self.mgmt_dropped_cap),
            (b"mg_auth_required", self.mg_auth_required),
            (b"disc_rate_drop", self.discovery_dropped_rate),
            (b"disc_src1024", self.discovery_from_port_1024),
            (b"setip_ignored", self.set_ip_ignored),
            (b"gen1024_ignored", self.gen1024_ignored),
            (b"cap_rate_drop", self.cap_rate_drop),
            (b"notowner_drop", self.notowner_drop),
            (b"reg7250_drop", self.reg7250_drop),
            (b"takeovers", self.takeovers),
            (b"icmp_unreach", self.icmp_unreach),
            (b"hp_rx", self.hp_rx),
            (b"hp_stale", self.hp_stale),
            (b"hp_resync", self.hp_resync),
            (b"hp_release", self.hp_release),
            (b"gap_1027", self.gap_1027),
            (b"gap_1029", self.gap_1029),
            (b"duc_foreign", self.duc_foreign),
            (b"duc_not_tx", self.duc_not_tx),
            (b"duc_cw_drop", self.duc_cw_drop),
            (b"duc_fifo_drop", self.duc_fifo_drop),
            (b"rx_lost", self.rx_lost),
            (b"rx_late", self.rx_late),
            (b"cw_speed_clamped", self.cw_speed_clamped),
            (b"cw_hang_clamped", self.cw_hang_clamped),
            (b"ll_unprobed", self.ll_unprobed),
            (b"drop_1024", d[0]),
            (b"drop_1025", d[1]),
            (b"drop_1026", d[2]),
            (b"drop_1027", d[3]),
            (b"drop_1029", d[4]),
            (b"drop_7250", d[5]),
            (b"drop_7251", d[6]),
            (FAULT_NAMES[0].0, f(0)),
            (FAULT_NAMES[1].0, f(1)),
            (FAULT_NAMES[2].0, f(2)),
            (FAULT_NAMES[3].0, f(3)),
            (FAULT_NAMES[4].0, f(4)),
            (FAULT_NAMES[5].0, f(5)),
            (FAULT_NAMES[6].0, f(6)),
            (FAULT_NAMES[7].0, f(7)),
            // Causes since power-on (A3.5 "Counters"): unknown is 0 while a start with no flag
            // counts as power loss (0068 addendum); watchdog is the independent and the window one.
            (b"reset_unknown", 0),
            (b"reset_software", self.resets[1]),
            (b"reset_watchdog", self.resets[2] + self.resets[3]),
            (b"reset_pin", self.resets[0]),
            (b"trip_count", self.trip_count),
        ]
    }

    /// The values of [`OWN_NAMES`], in its order.
    fn own_values(&self) -> [u64; OWN_NAMES.len()] {
        [
            self.hp_gap_max_us,
            self.hp_gap_duc_max_us,
            self.mgmt_requests,
            self.mgmt_replies,
            self.mgmt_dropped_source,
            self.mgmt_repeats,
            self.mgmt_auth_failures,
            self.discovery_answered,
            self.net_busy_pass_max_us,
            self.idle_pass_max_us,
            self.net_send_dropped,
            self.tx_check_first_us,
            self.resets[4],
            self.console_dropped,
            self.drdy_gap_max_us,
            self.wdg_gap_max_ms,
        ]
    }

    fn encode(&self, out: &mut [u8]) -> usize {
        let mut at = 0;
        // Table M-6 first (Table M-1), then this firmware's own (OWN_NAMES). Together they leave
        // at least STATS_ROOM_FREE bytes of A1.4's reply free (a host test pins it), so every name
        // is in every reply; the step maxima and the per-second loads are on the console
        // ([`LoadReport`]), not here.
        // Every entry fits by construction: Table M-6 and OWN_NAMES leave STATS_ROOM_FREE of the
        // reply free, which the host test get_stats_lists_every_name_with_room_to_spare_and_the_
        // load_line_has_the_rest pins (every name in the reply, in order). An entry that did not
        // fit would be left out, never write past the reply; debug_assert makes that a failure in
        // every debug build and host test instead of a silent gap (fw-m2's S2 on 9fa8e8de; "a
        // counter of Table M-6 never" missing). A release does not stop the radio over it.
        for (n, v) in self.table_m6() {
            let next = mgmt::payload::stat(out, at, n, v);
            debug_assert!(next.is_some(), "a Table M-6 entry did not fit the GET_STATS reply");
            at = next.unwrap_or(at);
        }
        for (n, v) in OWN_NAMES.iter().zip(self.own_values()) {
            let next = mgmt::payload::stat(out, at, n, v);
            debug_assert!(next.is_some(), "an own GET_STATS entry did not fit the reply");
            at = next.unwrap_or(at);
        }
        at
    }
}

/// What the server needs from the rest of the firmware for one request.
pub struct Ctx<'a> {
    pub now_ms: u64,
    /// Our address and netmask (source rule, A1.10).
    pub own_ip: [u8; 4],
    pub own_mask: [u8; 4],
    /// Encoded `IDENTIFY` TLV list without tag 12 (the server adds the window) and with tag 11
    /// as `secret_set`.
    pub identify: &'a mgmt::payload::Identify<'a>,
    /// Encoded `GET_CONFIG` reply payload (Table M-3, every item).
    pub config: &'a [u8],
    /// Encoded `GET_CALIBRATION` reply payload (Table M-1).
    pub calibration: &'a [u8],
    /// Fills a challenge from the hardware RNG; false if it failed.
    pub rng: &'a mut dyn FnMut(&mut [u8; 16]) -> bool,
    /// Set if a secret is stored.
    pub secret: Option<&'a [u8; 32]>,
    /// A G7250-P2 session runs (status 57 for calibration and region writes).
    pub p2_session: bool,
    /// TX armed or keyed on any level (status 50).
    pub armed: bool,
    /// C-3 is lost (A1.6 "Lost"; 0072 point 5): only a `SET_CONFIG` of every C-3 item ends it.
    pub c3_lost: bool,
    /// The update path (A1.8).
    pub update: &'a mut dyn Updater,
    /// This build takes a P-RX-2 candidate set (`calset::CANDIDATE_SOURCE`): only a test build
    /// with the app feature `prx2-candidate`; false in every product image.
    pub prx2_candidates: bool,
    /// The `GET_SENSORS_RAW` reply as the board encoded it from the sensor words it holds
    /// (0098); empty with no reading yet.
    pub sensors_raw: &'a [u8],
    /// The board's outputs of `RF_PATH_TEST` (0125), measurement builds only; `None` where the
    /// board cannot drive them, and the command is then unknown (16), as in a release.
    #[cfg(feature = "measurement")]
    pub rf_path: Option<&'a mut dyn crate::rf_path_test::Outputs>,
    /// A fault holds (SAFETY_STATE 1): `RF_PATH_TEST` gets 48 (spec 6e087db), measurement builds
    /// only.
    #[cfg(feature = "measurement")]
    pub in_fault: bool,
    /// A tick point (gate on the net-task sections, 30 Dec): the board runs the safety tick's
    /// check here (net.rs check_ticked: 1027, the key path, the limits) while armed or keyed, so a
    /// request's handling is never one stretch without a limit check. Called before and after the
    /// command's work and after its authentication. `None`: no tick (host tests).
    pub tick: Option<&'a mut dyn FnMut()>,
}

#[derive(Clone, Copy)]
struct Stored {
    addr: Addr,
    id: u32,
    command: u16,
    hash: [u8; 32],
    at_ms: u64,
    len: u16,
    reply: [u8; mgmt::MAX_REPLY],
}

#[derive(Clone, Copy)]
struct Challenge {
    addr: Addr,
    value: [u8; 16],
    at_ms: u64,
}

/// The authentication failures of one source address: the times of its last
/// `AUTH_FAIL_LIMIT`, oldest first (`count` of them are real, up to the limit).
#[derive(Clone, Copy)]
struct AuthFail {
    ip: [u8; 4],
    count: u8,
    at_ms: [u64; AUTH_FAIL_LIMIT as usize],
}

impl AuthFail {
    const fn new(ip: [u8; 4]) -> Self {
        AuthFail { ip, count: 0, at_ms: [0; AUTH_FAIL_LIMIT as usize] }
    }

    fn last_ms(&self) -> u64 {
        self.at_ms[AUTH_FAIL_LIMIT as usize - 1]
    }

    /// Under 34: its last five failures within 10 s, and less than 10 s since the last. A time
    /// that steps back reads as within the window (T-A1-85).
    fn limited(&self, now: u64) -> bool {
        self.count >= AUTH_FAIL_LIMIT && self.last_ms().saturating_sub(self.at_ms[0]) < AUTH_FAIL_WINDOW_MS && now.saturating_sub(self.last_ms()) < AUTH_FAIL_WINDOW_MS
    }

    /// No failure in the last 10 s: it can neither hold a 34 nor be part of five within 10 s
    /// with a next one, so its entry is free for another address.
    fn quiet(&self, now: u64) -> bool {
        self.count == 0 || now.saturating_sub(self.last_ms()) >= AUTH_FAIL_WINDOW_MS
    }

    fn push(&mut self, now: u64) {
        self.at_ms.rotate_left(1);
        self.at_ms[AUTH_FAIL_LIMIT as usize - 1] = now;
        self.count = (self.count + 1).min(AUTH_FAIL_LIMIT);
    }
}

/// `t_reset_wait` (A1.9 step 2; A3.9a item 1a), ms.
pub const T_RESET_WAIT_MS: u64 = 2_000;

/// A commanded reset's wait for RF gone (A1.9 step 2), at a pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResetWait {
    /// RF not gone yet, within `t_reset_wait`: the reply waits.
    Wait,
    /// RF gone: reply (status 0), relays, reset (steps 3-5).
    Reply,
    /// `t_reset_wait` over with RF still present: status 59, no reset ("RF not gone").
    Refuse,
}

/// RF is gone for a commanded reset (A1.9 step 2; fw-m2's B1 on 18f98451): no unkey run waits
/// for RF gone, no RF off is still owed, no key sequence is under way and nothing is keyed (the
/// key path's source and the TX core's transmission, which a key under way holds too). The net
/// task reads P2 during the wait, so an arm and an edge can start a key after the unkey.
pub fn rf_gone_for_reset(unkey_pending: bool, rf_off_owed: bool, key_run_pending: bool, keyed: bool) -> bool {
    !(unkey_pending || rf_off_owed || key_run_pending || keyed)
}

/// An arm request gets `MAINTENANCE` (Table A3-1 event 11): during an update (A1.8), on an
/// unconfirmed trial image (A1.8; T-A1-24), and from the acceptance of a commanded reset until
/// the reset or its 59 (A1.9, spec 976e69e1; fw-m2's B1: no key can start during the wait for RF
/// gone). After a 59 the fault state rejects it with `IN_FAULT`.
pub fn arm_maintenance(update_in_progress: bool, trial: bool, reset_under_way: bool) -> bool {
    update_in_progress || trial || reset_under_way
}

/// The wait of A1.9 step 2 at `now_ms`, begun at `since_ms` (the unkey, which comes in the same
/// pass as the command's receipt, or the receipt if the radio was not keyed): RF gone first,
/// at any time; else the bound.
pub fn reset_wait(since_ms: u64, now_ms: u64, rf_gone: bool) -> ResetWait {
    if rf_gone {
        ResetWait::Reply
    } else if now_ms.saturating_sub(since_ms) >= T_RESET_WAIT_MS {
        ResetWait::Refuse
    } else {
        ResetWait::Wait
    }
}

/// An address change (Table A3-1 event 9: a Set IP, a management network change, A1.6 C-1, or
/// DHCP, A1.11a: another address or netmask at a renewal, the lease's end, DHCPNAK, a conflict)
/// at `now_ms`, the session ended at `since_ms` (the unkey, the arm dropped): the old address
/// stays in use, and the new one is not taken, until RF is gone (A1.11a; A3.9a item 1), or at
/// most until `t_reset_wait` from the unkey, where the address change proceeds (A3.9a item 1a;
/// RF still present is RF_NOT_KEYED, the unkey run's). True when the change may proceed.
pub fn address_change_proceeds(since_ms: u64, now_ms: u64, rf_gone: bool) -> bool {
    reset_wait(since_ms, now_ms, rf_gone) != ResetWait::Wait
}

/// The management server; `W` is the memory of its log ring (the board: RAM kept over a reset).
pub struct Server<W = [u64; logring::WORDS]> {
    repeat: [Option<Stored>; HOSTS],
    challenges: [Option<Challenge>; HOSTS],
    /// A1.10 (spec 2faf8fb8): the failures of the tracked addresses; an entry is taken over only
    /// when free (`AuthFail::quiet`), so one under 34 is never evicted while its 34 holds.
    fails: [Option<AuthFail>; AUTH_FAIL_HOSTS],
    /// The one shared entry of the untracked addresses (its `ip` unused): their failures while
    /// no entry is free.
    fails_shared: AuthFail,
    per_source: RateLimit<16>,
    identify_all: RateLimit<1>,
    identify_off_subnet: RateLimit<1>,
    /// Network up since (window start); `None` until the network is up.
    net_up_ms: Option<u64>,
    window_used: bool,
    pub stats: Stats,
    /// Write session holder and the time of its last refresh (A1.10).
    writer: Option<(Addr, u64)>,
    /// The request being handled refreshed the write session: its idle time does not run until
    /// the reply is sent ([`Self::reply_sent`]; A1.10; 0077 point 2).
    writer_executing: bool,
    /// The radio's address and netmask at the last request: a change of either ends the write
    /// session and drops the challenges and stored replies (A1.10; 0074 point 9).
    own: Option<([u8; 4], [u8; 4])>,
    /// The `READ_LOG` page being built left entries after it: flag bit 1 in its reply (A1.7;
    /// 0074 point 6).
    more: bool,
    /// A commanded reset is under way (A1.9 "One commanded reset at a time").
    reset_pending: bool,
    /// The accepted commanded reset whose reply waits for RF gone (A1.9 step 2): its host and
    /// request id. A repeat of it meanwhile gets status 1, not stored (step 3).
    reset_held: Option<(Addr, u32)>,
    /// The operator's measurement flag (0105): its cap in mW PEP, 0 with no flag; and whether a
    /// flag has been set since the start (the first one is at most 5 W). RAM only.
    #[cfg(feature = "measurement")]
    measurement_cap: u32,
    #[cfg(feature = "measurement")]
    measurement_set_once: bool,
    /// A `SET_MEASUREMENT_FLAG` was accepted since the board last took it
    /// ([`Server::take_measurement_command`]).
    #[cfg(feature = "measurement")]
    measurement_command: bool,
    /// The flag's drive cap, 0-255 (0105 as amended, a321d95); 0 with no flag.
    #[cfg(feature = "measurement")]
    measurement_drive_cap: u8,
    /// The test state of `RF_PATH_TEST` (0125), measurement builds only.
    #[cfg(feature = "measurement")]
    rf_path_state: crate::rf_path_test::TestState,
    /// A 5-byte `RF_PATH_TEST` wrote the ATU latches since the start (0127; RAM only): the board
    /// refuses every arm with `NOT_CALIBRATED` and `ATU_STATE` reads 5 until the next start.
    #[cfg(feature = "measurement")]
    atu_latches: bool,
    /// The challenge the current authenticated request used (`CHANGE_SECRET` mask, Table M-1).
    used_challenge: [u8; 16],
    /// Effects of the last request for the board (store, network, reset), in order.
    pub effects: heapless::Vec<Effect, 4>,
    pub log: Log<W>,
}

fn is_broadcast_source(ip: [u8; 4], own: [u8; 4], mask: [u8; 4]) -> bool {
    ip == [255; 4] || ip == [0; 4] || (netcfg::valid_mask(mask) && ip == netcfg::directed_broadcast(own, mask)) || ip[0] >= 224
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    /// A server with an empty log in its own memory (host tests).
    pub fn new() -> Self {
        Self::with_log(logring::Ring::open([0; logring::WORDS], true).0)
    }
}

impl<W: logring::Words> Server<W> {
    /// The chip reported a received ICMP "port unreachable" for `at` (B11.9, B11.10;
    /// T-B11-09). For the owner's port (its source port, A2.2, or its register destination,
    /// B8.1) it is counted in `icmp_unreach` (Table M-6) and logged once (A1.7); returns whether
    /// it was. The session is only read: an ICMP message never ends it (B11.10; 0020 §28).
    pub fn port_unreachable(&mut self, session: &crate::session::Session, at: Addr, now: u64) -> bool {
        let owners = session.owner().is_some_and(|o| at == o) || session.register_destination().is_some_and(|d| at == d);
        if owners {
            self.stats.icmp_unreach += 1;
            let [a, b, c, d] = at.0;
            self.log.push(now, format_args!("ICMP port unreachable for the owner's port {a}.{b}.{c}.{d}:{}; session kept", at.1));
        }
        owners
    }

    /// A server with `ring` as its log. Made by [`Self::init_at`], the one place of its initial
    /// values.
    pub fn with_log(ring: logring::Ring<W>) -> Self {
        let mut s = core::mem::MaybeUninit::<Self>::uninit();
        // SAFETY: `init_at` writes every field (`_every_field_is_written`).
        unsafe {
            Self::init_at(s.as_mut_ptr(), ring);
            s.assume_init()
        }
    }

    /// Write a new server with `ring` as its log at `p`, field by field: the board's static is
    /// made in place, with no 14-KB temporary on the stack that is then moved
    /// (board/check-stack.py).
    ///
    /// # Safety
    /// `p` is valid for writes and aligned. What it held is overwritten without a drop.
    pub unsafe fn init_at(p: *mut Self, ring: logring::Ring<W>) {
        use core::ptr::addr_of_mut;
        // SAFETY: the caller's.
        unsafe {
            addr_of_mut!((*p).repeat).write([None; HOSTS]);
            addr_of_mut!((*p).challenges).write([None; HOSTS]);
            addr_of_mut!((*p).fails).write([None; AUTH_FAIL_HOSTS]);
            addr_of_mut!((*p).fails_shared).write(AuthFail::new([0; 4]));
            addr_of_mut!((*p).per_source).write(RateLimit::new(20, 100));
            addr_of_mut!((*p).identify_all).write(RateLimit::new(u16::MAX, 50));
            addr_of_mut!((*p).identify_off_subnet).write(RateLimit::new(u16::MAX, 10));
            addr_of_mut!((*p).net_up_ms).write(None);
            addr_of_mut!((*p).window_used).write(false);
            addr_of_mut!((*p).stats).write(Stats {
                    mgmt_requests: 0,
                    mgmt_replies: 0,
                    mgmt_dropped_not_request: 0,
                    mgmt_dropped_source: 0,
                    mgmt_dropped_rate: 0,
                    mgmt_repeats: 0,
                    mgmt_auth_failures: 0,
                    mg_auth_required: 0,
                    discovery_answered: 0,
                    discovery_dropped_rate: 0,
                    discovery_from_port_1024: 0,
                    set_ip_ignored: 0,
                    cw_hang_clamped: 0,
                    cw_speed_clamped: 0,
                    takeovers: 0,
                    net_busy_pass_max_us: 0,
                    idle_pass_max_us: 0,
                    hp_gap_max_us: 0,
                    hp_gap_duc_max_us: 0,
                    chip_long_polls: 0,
                    spi_dma_stuck: 0,
                    limits_gap_max_us: 0,
                    net_send_dropped: 0,
                    ll_unprobed: 0,
                    tx_check_first_us: 0,
                    fault_entries: [0; 3],
                    resets: [0; 5],
                    wakes_per_s: [0; LOADS],
                    busy_us_per_s: [0; LOADS],
                    console_dropped: 0,
                    drdy_gap_max_us: 0,
                    wdg_gap_max_ms: 0,
                    hp_rx: 0,
                    steps: [0; STEPS],
                    pass_per_s: [0; PASSES],
                    mgmt_dropped_cap: 0,
                    gen1024_ignored: 0,
                    cap_rate_drop: 0,
                    notowner_drop: 0,
                    reg7250_drop: 0,
                    icmp_unreach: 0,
                    hp_stale: 0,
                    hp_resync: 0,
                    hp_release: 0,
                    short_seen: [0; 4],
                    subnet_seen: [0; 6],
                    gap_1027: 0,
                    gap_1029: 0,
                    duc_foreign: 0,
                    duc_not_tx: 0,
                    duc_cw_drop: 0,
                    duc_fifo_drop: 0,
                    rx_lost: 0,
                    rx_late: 0,
                    drop_port: [0; 7],
                    trip_count: 0,
                });
            addr_of_mut!((*p).writer).write(None);
            addr_of_mut!((*p).writer_executing).write(false);
            addr_of_mut!((*p).own).write(None);
            addr_of_mut!((*p).more).write(false);
            addr_of_mut!((*p).reset_pending).write(false);
            addr_of_mut!((*p).reset_held).write(None);
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).measurement_cap).write(0);
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).measurement_set_once).write(false);
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).measurement_command).write(false);
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).measurement_drive_cap).write(0);
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).rf_path_state).write(crate::rf_path_test::TestState::new());
            #[cfg(feature = "measurement")]
            addr_of_mut!((*p).atu_latches).write(false);
            addr_of_mut!((*p).used_challenge).write([0; 16]);
            addr_of_mut!((*p).effects).write(heapless::Vec::new());
            addr_of_mut!((*p).log).write(Log(ring));
        }
    }

    /// Fails to compile when a field is added to the server and not to [`Self::init_at`]: the
    /// pattern names every field, with no `..`.
    #[allow(dead_code)]
    fn _every_field_is_written(s: &Self) {
        let Server { repeat: _, challenges: _, fails: _, fails_shared: _, per_source: _, identify_all: _, identify_off_subnet: _, net_up_ms: _, window_used: _, stats: _, writer: _, writer_executing: _, own: _, more: _, reset_pending: _, reset_held: _, #[cfg(feature = "measurement")] measurement_cap: _, #[cfg(feature = "measurement")] measurement_set_once: _, #[cfg(feature = "measurement")] measurement_command: _, #[cfg(feature = "measurement")] measurement_drive_cap: _, #[cfg(feature = "measurement")] rf_path_state: _, #[cfg(feature = "measurement")] atu_latches: _, used_challenge: _, effects: _, log: _ } = s;
    }

    /// Every pass (0125): the test state of `RF_PATH_TEST` ends 2 s after its last request. True
    /// if it ended now.
    #[cfg(feature = "measurement")]
    pub fn rf_path_poll(&mut self, now_ms: u64, out: &mut dyn crate::rf_path_test::Outputs) -> bool {
        self.rf_path_state.poll(now_ms, out)
    }

    /// 0125 (a): a test state ends at a session start or a fault entry: when a session runs or
    /// a fault holds. The board asks at every pass and before each register packet, so it ends
    /// at a session's start before any arm write, which comes only in a register packet (M4 step
    /// 3 note; net.rs). True if one stood and ended.
    #[cfg(feature = "measurement")]
    pub fn rf_path_end_if(&mut self, session_running: bool, in_fault: bool, out: &mut dyn crate::rf_path_test::Outputs) -> bool {
        (session_running || in_fault) && self.rf_path_state.end(out)
    }

    /// Whether a 5-byte `RF_PATH_TEST` wrote the ATU latches since the start (0127): the board
    /// then refuses every arm with `NOT_CALIBRATED` (TxCore::atu_latches_written).
    #[cfg(feature = "measurement")]
    pub fn atu_latches_written(&self) -> bool {
        self.atu_latches
    }

    /// Whether a test state of `RF_PATH_TEST` stands (0125): the TX path check judges only PB14
    /// and the bias channels then (`txpath::judged_in_rf_path_test`).
    #[cfg(feature = "measurement")]
    pub fn rf_path_active(&self) -> bool {
        self.rf_path_state.active()
    }

    /// The measurement flag's cap in mW PEP, 0 with no flag (0105).
    #[cfg(feature = "measurement")]
    pub fn measurement_cap(&self) -> u32 {
        self.measurement_cap
    }

    /// The measurement flag's drive cap, 0-255; 0 with no flag (0105, a321d95).
    #[cfg(feature = "measurement")]
    pub fn measurement_drive_cap(&self) -> u8 {
        self.measurement_drive_cap
    }

    /// Whether a `SET_MEASUREMENT_FLAG` was accepted since the last call (measurement::sync,
    /// g7250_radio::mgmt::write::flag_sync): its flag is applied, not taken for a dropped one.
    #[cfg(feature = "measurement")]
    pub fn take_measurement_command(&mut self) -> bool {
        core::mem::take(&mut self.measurement_command)
    }

    /// A session end or a fault entry cleared the flag (0105 point 3; the board mirrors the TX
    /// core's flag here).
    #[cfg(feature = "measurement")]
    pub fn clear_measurement(&mut self) {
        self.measurement_cap = 0;
        self.measurement_drive_cap = 0;
    }

    /// The network came up: the first-secret window starts (A1.10).
    pub fn network_up(&mut self, now_ms: u64) {
        if self.net_up_ms.is_none() {
            self.net_up_ms = Some(now_ms);
        }
    }

    /// First-secret window: open, seconds left (A1.10; IDENTIFY tag 12).
    /// Clear the effects of the previous request (call before `handle`).
    pub fn take_effects(&mut self) -> heapless::Vec<Effect, 4> {
        core::mem::take(&mut self.effects)
    }

    pub fn window(&self, now_ms: u64, secret_set: bool) -> (bool, u16) {
        match self.net_up_ms {
            Some(t0) if !secret_set && !self.window_used => {
                let end = t0 + FIRST_SECRET_WINDOW_MS;
                if now_ms < end { (true, (end - now_ms).div_ceil(1000) as u16) } else { (false, 0) }
            }
            _ => (false, 0),
        }
    }

    fn lru_slot<T: Copy>(slots: &[Option<T>; HOSTS], key: impl Fn(&T) -> bool, age: impl Fn(&T) -> u64) -> usize {
        if let Some(i) = slots.iter().position(|s| s.as_ref().is_some_and(&key)) {
            return i;
        }
        if let Some(i) = slots.iter().position(|s| s.is_none()) {
            return i;
        }
        let mut best = 0;
        for (i, s) in slots.iter().enumerate() {
            if age(s.as_ref().unwrap()) < age(slots[best].as_ref().unwrap()) {
                best = i;
            }
        }
        best
    }

    /// A1.10: 34 after 5 failures from one address within 10 s (its last five, the newest less
    /// than 10 s after the oldest), until 10 s have passed without a failure from it. An address
    /// with no entry is under the shared entry's 34: 5 failures of untracked addresses within
    /// 10 s put every untracked address under 34 until 10 s pass without an untracked failure
    /// (spec 2faf8fb8). A time that steps back reads as within the window (T-A1-85).
    fn auth_limited(&self, ip: [u8; 4], now: u64) -> bool {
        match self.fails.iter().flatten().find(|f| f.ip == ip) {
            Some(f) => f.limited(now),
            None => self.fails_shared.limited(now),
        }
    }

    /// A failure from `ip`: to its entry; else to a free one (empty, or `AuthFail::quiet`), which
    /// starts with no failures, a tracked address keeping its own count; else, with no entry
    /// free, to the shared entry (A1.10, spec 2faf8fb8; fw-m2's F1 on 6aa6e5e8). An address under
    /// the shared entry's 34 is refused before it can fail, so it takes no entry while that holds.
    fn auth_failed(&mut self, ip: [u8; 4], now: u64) {
        self.stats.mgmt_auth_failures += 1;
        let i = match self.fails.iter().position(|f| f.is_some_and(|f| f.ip == ip)) {
            Some(i) => Some(i),
            None => self.fails.iter().position(|f| f.is_none()).or_else(|| self.fails.iter().position(|f| f.is_some_and(|f| f.quiet(now)))).inspect(|&i| {
                self.fails[i] = Some(AuthFail::new(ip));
            }),
        };
        match i {
            Some(i) => self.fails[i].as_mut().unwrap().push(now),
            None => self.fails_shared.push(now),
        }
    }

    /// Handle one datagram from `src`; returns the reply length in `out`, or `None` for no reply.
    pub fn handle(&mut self, src: Addr, d: &[u8], ctx: &mut Ctx<'_>, out: &mut [u8; mgmt::MAX_REPLY]) -> Option<usize> {
        let now = ctx.now_ms;
        self.writer_executing = false;
        // An address or netmask change since the last request (a SET_CONFIG answered first, a
        // DHCP lease, a link-local fall-back): the write session ends and no challenge or stored
        // reply of the old address counts. A renewal with the same address changes nothing
        // (A1.10; 0074 point 9).
        let own = (ctx.own_ip, ctx.own_mask);
        if self.own.is_some_and(|o| o != own) {
            self.writer = None;
            self.challenges = [None; HOSTS];
            self.repeat = [None; HOSTS];
        }
        self.own = Some(own);
        let req = match mgmt::check(d) {
            Incoming::Drop => {
                self.stats.drop_port[6] += 1;
                return None;
            }
            Incoming::DropNotRequest => {
                self.stats.mgmt_dropped_not_request += 1;
                self.stats.drop_port[6] += 1;
                return None;
            }
            Incoming::Answer { request_id, command, status } => {
                self.stats.mgmt_requests += 1;
                if !self.source_ok(src, false, ctx) || !self.rate_ok(src, false, ctx) {
                    return None;
                }
                return self.reply(out, request_id, command, status, &[]);
            }
            Incoming::Request(r) => r,
        };
        self.stats.mgmt_requests += 1;
        let cmd = req.command.unwrap();
        // 0125: any request but RF_PATH_TEST and the reads ends a test state, whatever its answer.
        #[cfg(feature = "measurement")]
        if crate::rf_path_test::ends_test_state(cmd)
            && let Some(o) = ctx.rf_path.as_deref_mut()
        {
            self.rf_path_state.end(o);
        }
        // 0105, 0125: a release does not know SET_MEASUREMENT_FLAG nor RF_PATH_TEST: 16, as any
        // unknown command. Their handlers and state are in a measurement build only (feature
        // `measurement`); RF_PATH_TEST also needs the board's outputs.
        #[cfg(feature = "measurement")]
        let no_rf_path = cmd == Command::RfPathTest && ctx.rf_path.is_none();
        #[cfg(not(feature = "measurement"))]
        let no_rf_path = false;
        if (matches!(cmd, Command::SetMeasurementFlag | Command::RfPathTest) && !cfg!(feature = "measurement")) || no_rf_path {
            if !self.source_ok(src, false, ctx) || !self.rate_ok(src, false, ctx) {
                return None;
            }
            return self.reply(out, req.header.request_id, req.header.command, Status::UnknownCommand, &[]);
        }
        let identify = cmd == Command::Identify;
        if !self.source_ok(src, identify, ctx) {
            return None;
        }
        // Repeat (A1.4): same host, id, command and payload hash within 5 s.
        let hash = auth::sha256(req.payload);
        if let Some(s) = self.repeat.iter().flatten().find(|s| {
            s.addr == src && s.id == req.header.request_id && s.command == req.header.command && s.hash == hash && now.saturating_sub(s.at_ms) < REPEAT_MS
        }) {
            let s = *s;
            if !self.rate_ok(src, identify, ctx) {
                return None;
            }
            self.stats.mgmt_repeats += 1;
            // A1.9 step 3: a repeat of the accepted commanded reset during steps 1-2 (its reply
            // waits for RF gone) gets 1, not stored; after step 3 the stored reply.
            if self.reset_held == Some((src, s.id)) {
                return self.reply(out, s.id, s.command, Status::InProgress, &[]);
            }
            out[..s.len as usize].copy_from_slice(&s.reply[..s.len as usize]);
            self.stats.mgmt_replies += 1;
            return Some(s.len as usize);
        }
        if !self.rate_ok(src, identify, ctx) {
            return None;
        }
        // A payload without its command's size or structure: 17 in the framing group, before
        // authentication and every state check (A1.4 "Malformed payload"; 0056).
        self.more = false;
        Self::tick_point(ctx);
        let (status, n) = if mgmt::payload::well_formed(cmd, req.payload) { self.execute(src, cmd, &req, ctx, out) } else { (Status::Malformed, 0) };
        Self::tick_point(ctx);
        let id = req.header.request_id;
        // Build the reply in place: the payload was written at out[HEADER_LEN..].
        let mut tmp = [0u8; mgmt::MAX_REPLY - mgmt::HEADER_LEN];
        tmp[..n].copy_from_slice(&out[mgmt::HEADER_LEN..mgmt::HEADER_LEN + n]);
        let len = self.reply(out, id, cmd as u16, status, &tmp[..n])?;
        if self.more {
            out[7] |= mgmt::FLAG_MORE; // header flags (Table M-1)
        }
        let i = Self::lru_slot(&self.repeat, |s| s.addr == src, |s| s.at_ms);
        let mut st = Stored { addr: src, id, command: cmd as u16, hash, at_ms: now, len: len as u16, reply: [0; mgmt::MAX_REPLY] };
        st.reply[..len].copy_from_slice(&out[..len]);
        self.repeat[i] = Some(st);
        Some(len)
    }

    /// The reply just built for `src` was sent at `now_ms` (after any flash work of its request,
    /// in the request or after it): the stored reply's time becomes that, so that the A1.4
    /// repeat window counts from the reply. Retransmissions sent during the flash work wait in
    /// the socket buffer and are read only after the reply; they are then repeats, answered
    /// from the stored reply, never executed again (0069 point 3).
    /// For the write-session holder's own request that refreshed the session, the 60 s idle time
    /// runs again from the reply (A1.10; 0077 point 2).
    pub fn reply_sent(&mut self, src: Addr, now_ms: u64) {
        if core::mem::take(&mut self.writer_executing)
            && let Some((h, t)) = self.writer.as_mut()
                && *h == src {
                    *t = (*t).max(now_ms);
                }
        if let Some(i) = self.repeat.iter().enumerate().filter_map(|(i, s)| s.filter(|s| s.addr == src).map(|s| (i, s.at_ms))).max_by_key(|x| x.1).map(|x| x.0)
            && let Some(s) = self.repeat[i].as_mut() {
                s.at_ms = s.at_ms.max(now_ms);
            }
    }

    /// A1.9 step 2: the reply just built for `src`, a commanded reset's (status 0, stored), waits
    /// until RF is gone. Until [`Self::release_reset_reply`] or [`Self::refuse_reset`] a repeat
    /// of it gets 1, not stored, and the reset stays under way (a second one gets 1 or 35).
    pub fn hold_reset_reply(&mut self, src: Addr) {
        self.reset_held = self.newest_stored(src).and_then(|i| self.repeat[i]).map(|s| (src, s.id));
    }

    /// RF is gone (A1.9 step 3): the held reply goes out now, `out` gets it; a repeat from now
    /// on gets the stored reply. Returns its host and length.
    pub fn release_reset_reply(&mut self, out: &mut [u8; mgmt::MAX_REPLY]) -> Option<(Addr, usize)> {
        let (src, id) = self.reset_held.take()?;
        let s = self.repeat.iter().flatten().find(|s| s.addr == src && s.id == id)?;
        out[..s.len as usize].copy_from_slice(&s.reply[..s.len as usize]);
        Some((src, s.len as usize))
    }

    /// RF not gone within `t_reset_wait` (A1.9 "RF not gone"; 0022 §59): no reset. The reset is
    /// no longer under way, so a later commanded reset follows the same rule; logged. A held
    /// reply becomes status 59 with no payload, in `out` and in the store, so that its repeat
    /// gets 59: returns its host and length. With no reply held (it went out at RF gone and a key
    /// came after it, fw-m2's B1; or a restart without a reply) only the reset ends: `None`.
    pub fn refuse_reset(&mut self, now_ms: u64, out: &mut [u8; mgmt::MAX_REPLY]) -> Option<(Addr, usize)> {
        self.reset_pending = false;
        self.log.push(now_ms, format_args!("reset refused: RF present"));
        let (src, id) = self.reset_held.take()?;
        let i = self.repeat.iter().position(|s| s.is_some_and(|s| s.addr == src && s.id == id))?;
        let mut st = self.repeat[i]?;
        let len = mgmt::build_reply(out, st.id, st.command, Status::RfPresent, &[]).ok()?;
        st.len = len as u16;
        st.reply[..len].copy_from_slice(&out[..len]);
        self.repeat[i] = Some(st);
        Some((src, len))
    }

    /// A commanded reset is under way: from its acceptance until the reset, or until its 59
    /// ([`Self::refuse_reset`]) (A1.9; spec 976e69e1: arms get `MAINTENANCE` meanwhile).
    pub fn reset_under_way(&self) -> bool {
        self.reset_pending
    }

    /// Whether a commanded reset's reply waits for RF gone ([`Self::hold_reset_reply`]).
    pub fn reset_held(&self) -> bool {
        self.reset_held.is_some()
    }

    fn newest_stored(&self, src: Addr) -> Option<usize> {
        self.repeat.iter().enumerate().filter_map(|(i, s)| s.filter(|s| s.addr == src).map(|s| (i, s.at_ms))).max_by_key(|x| x.1).map(|x| x.0)
    }

    /// The reply just built for `src` (the newest in the repeat cache) becomes `status` with no
    /// payload, in `out` and in the cache, so that a repeat gets the same: a store write that
    /// failed after the command was accepted (B2.3 "flash work that fails": 55, the old values
    /// kept; 0065 point 2). Returns the new length.
    pub fn fail_reply(&mut self, src: Addr, status: Status, out: &mut [u8; mgmt::MAX_REPLY]) -> Option<usize> {
        let i = self.repeat.iter().enumerate().filter_map(|(i, s)| s.filter(|s| s.addr == src).map(|s| (i, s.at_ms))).max_by_key(|x| x.1)?.0;
        let s = self.repeat[i]?;
        let len = mgmt::build_reply(out, s.id, s.command, status, &[]).ok()?;
        let mut st = s;
        st.len = len as u16;
        st.reply[..len].copy_from_slice(&out[..len]);
        self.repeat[i] = Some(st);
        Some(len)
    }

    fn source_ok(&mut self, src: Addr, identify: bool, ctx: &Ctx<'_>) -> bool {
        let ok = !is_broadcast_source(src.0, ctx.own_ip, ctx.own_mask)
            && (identify || netcfg::own_subnet(ctx.own_ip, ctx.own_mask, src.0));
        if !ok {
            self.stats.mgmt_dropped_source += 1;
            self.stats.drop_port[6] += 1;
        }
        ok
    }

    fn rate_ok(&mut self, src: Addr, identify: bool, ctx: &Ctx<'_>) -> bool {
        let now = ctx.now_ms;
        // 20 replies per second per source (mg_rate_drop), then the caps (mg_cap_drop): 100 in
        // all, and of these IDENTIFY 50 in all and of those 10 from outside the subnet (A1.10
        // "Total reply caps"; Table M-6; 402ecbd8). Each limit counts replies sent: a request
        // dropped by one takes no place under the others, and is counted once.
        use g7250_proto::ratelimit::Verdict;
        let inside = netcfg::own_subnet(ctx.own_ip, ctx.own_mask, src.0);
        let v = self.per_source.verdict(src.0, src.1, now);
        if v == Verdict::Source {
            self.stats.mgmt_dropped_rate += 1;
            self.stats.drop_port[6] += 1;
            return false;
        }
        let ok = v == Verdict::Ok
            && (!identify || (self.identify_all.verdict([0; 4], 0, now) == Verdict::Ok && (inside || self.identify_off_subnet.verdict([0; 4], 0, now) == Verdict::Ok)));
        if !ok {
            self.stats.mgmt_dropped_cap += 1;
            self.stats.drop_port[6] += 1;
            return false;
        }
        self.per_source.record(src.0, src.1, now);
        if identify {
            self.identify_all.record([0; 4], 0, now);
            if !inside {
                self.identify_off_subnet.record([0; 4], 0, now);
            }
        }
        true
    }

    fn reply(&mut self, out: &mut [u8; mgmt::MAX_REPLY], id: u32, command: u16, status: Status, payload: &[u8]) -> Option<usize> {
        let n = mgmt::build_reply(out, id, command, status, payload).ok()?;
        self.stats.mgmt_replies += 1;
        Some(n)
    }

    /// Run the command; the payload goes to `out[HEADER_LEN..]`. Returns (status, payload length).
    /// A tick point ([`Ctx::tick`]).
    fn tick_point(ctx: &mut Ctx<'_>) {
        if let Some(t) = ctx.tick.as_deref_mut() {
            t();
        }
    }

    fn execute(&mut self, src: Addr, cmd: Command, req: &mgmt::Request<'_>, ctx: &mut Ctx<'_>, out: &mut [u8; mgmt::MAX_REPLY]) -> (Status, usize) {
        let now = ctx.now_ms;
        let p = &mut out[mgmt::HEADER_LEN..];
        if cmd.needs_auth() {
            // A1.3 order: 32, 33, 34 come before command-specific codes.
            if self.auth_limited(src.0, now) {
                return (Status::RateLimited, 0);
            }
            // No trailer, or no secret to verify it with: 32, executed not, counted, and not an
            // authentication failure: toward no 34, no challenge used, no session refreshed
            // (A1.10 "No secret, no HMAC"; 0080).
            let (Some(trailer), Some(secret)) = (req.trailer, ctx.secret) else {
                self.stats.mg_auth_required += 1;
                return (Status::AuthRequired, 0);
            };
            let ok = match self.take_challenge(src, now) {
                Some(ch) => {
                    self.used_challenge = ch;
                    auth::verify(secret, &ch, req.signed, trailer)
                }
                None => false,
            };
            if !ok {
                self.auth_failed(src.0, now);
                self.log.push(now, format_args!("auth failure from {}.{}.{}.{}:{}", src.0[0], src.0[1], src.0[2], src.0[3], src.1));
                return (Status::AuthFailed, 0);
            }
            // After the authentication (its HMAC), before the write's own work: a tick point.
            Self::tick_point(ctx);
            return self.write(src, cmd, req, ctx, p);
        }
        match cmd {
            Command::Identify => {
                let mut id = *ctx.identify;
                id.window = self.window(now, ctx.secret.is_some());
                id.secret_set = ctx.secret.is_some();
                match id.encode(p) {
                    Some(n) => (Status::Ok, n),
                    None => (Status::TooLarge, 0),
                }
            }
            Command::GetStats => {
                let n = self.stats.encode(p);
                (Status::Ok, n)
            }
            Command::GetChallenge => {
                if self.auth_limited(src.0, now) {
                    return (Status::RateLimited, 0);
                }
                let mut c = [0u8; 16];
                if !(ctx.rng)(&mut c) {
                    return (Status::NotSupported, 0);
                }
                let i = Self::lru_slot(&self.challenges, |x| x.addr == src, |x| x.at_ms);
                self.challenges[i] = Some(Challenge { addr: src, value: c, at_ms: now });
                p[..16].copy_from_slice(&c);
                (Status::Ok, 16)
            }
            Command::GetConfig => write::config_reply(ctx.config, p).map_or((Status::TooLarge, 0), |n| (Status::Ok, n)),
            Command::GetCalibration => copy(p, ctx.calibration),
            // 0098: a read, no authentication, with or without a session; reading
            // changes nothing.
            Command::GetSensorsRaw => copy(p, ctx.sensors_raw),
            Command::SetFirstSecret => self.set_first_secret(src, req.payload, ctx),
            Command::ReadLog => self.read_log(req.payload, p),
            Command::UpdateStatus => {
                // A read, answered at any time (A1.8; 0022 §51).
                let (state, received, count) = ctx.update.status();
                let u = mgmt::payload::UpdateStatus { state, received, count, sectors_written: 0 };
                p[..10].copy_from_slice(&u.encode());
                (Status::Ok, 10)
            }
            // Unauthenticated but not built yet: SET_FIRST_SECRET (step 4), READ_LOG,
            // UPDATE_STATUS (with the update path).
            _ => (Status::NotSupported, 0),
        }
    }

    /// The host's challenge, if fresh; it is used up (A1.10: one request, 10 s).
    fn take_challenge(&mut self, src: Addr, now: u64) -> Option<[u8; 16]> {
        let i = self.challenges.iter().position(|c| c.as_ref().is_some_and(|c| c.addr == src))?;
        let c = self.challenges[i].take()?;
        if now.saturating_sub(c.at_ms) < CHALLENGE_MS { Some(c.value) } else { None }
    }
}

fn copy(p: &mut [u8], src: &[u8]) -> (Status, usize) {
    if src.len() > p.len() {
        return (Status::TooLarge, 0);
    }
    p[..src.len()].copy_from_slice(src);
    (Status::Ok, src.len())
}

#[cfg(test)]
mod drop_tests {
    use super::*;

    #[test]
    fn an_address_change_proceeds_only_once_rf_is_gone_or_at_t_reset_wait_a1_11a_t_a1_35() {
        // T-A1-35 (emu ek22 on 1aa884f7): a DHCP renewal with another address while keyed; the
        // image took the new address 30 ms before the unkey's bias reached 0 and 60 ms before
        // RF was gone. A1.11a, Table A3-1 event 9: unkey, drop the arm, then the new address
        // only after RF is gone, the wait bounded by t_reset_wait (A3.9a item 1a).
        let since = 10_866;
        assert!(!address_change_proceeds(since, since, false), "at the unkey, RF not gone: the old address stays");
        assert!(!address_change_proceeds(since, since + 30, false), "the bias at 0, RF still not gone (t_rf_off 30 ms)");
        assert!(address_change_proceeds(since, since + 60, true), "RF gone: the new address");
        assert!(address_change_proceeds(since, since, true), "not keyed, nothing to wait for: at once");
        assert!(!address_change_proceeds(since, since + T_RESET_WAIT_MS - 1, false));
        assert!(address_change_proceeds(since, since + T_RESET_WAIT_MS, false), "at t_reset_wait it proceeds (A3.9a item 1a)");
    }

    #[test]
    fn short_and_stale_packets_count_in_drop_port_beside_their_own_counters_b11_1() {
        // L1 and L2 for Table M-6: short packets on 1025-1027 and stale ones on 1027 are discards
        // of their port; the other discards of a port stay (deltas), and nothing counts twice.
        let mut s = Stats::default();
        s.drop_port[3] = 2; // other discards of 1027 already counted
        s.set_hp_order(3, 0, 0);
        s.set_short_drops([1, 4, 5, 6]);
        assert_eq!(&s.drop_port[1..4], &[4, 5, 2 + 3 + 6]);
        // Copied again every pass: only what is new adds.
        s.set_hp_order(4, 0, 0);
        s.set_short_drops([1, 4, 7, 6]);
        s.set_short_drops([1, 4, 7, 6]);
        assert_eq!(&s.drop_port[1..4], &[4, 7, 2 + 4 + 6]);
        assert_eq!(s.short_seen, [1, 4, 7, 6]);
    }

    #[test]
    fn packets_from_outside_the_subnet_count_in_their_port_b11_15() {
        // B11.1, B11.15: each is a discard of its port. Ports the board sets whole every pass
        // (1024, 1029, 7250) get the count added on top; the others (1025-1027) take the delta,
        // so the short and stale packets already there stay.
        let mut s = Server::new().stats;
        s.drop_port[2] = 3; // short packets of 1026, already counted
        let whole = [true, false, false, false, true, true];
        for pass in 0..3 {
            // The board's whole ports, set again every pass.
            (s.drop_port[0], s.drop_port[4], s.drop_port[5]) = (10, 20, 30);
            s.set_subnet_drops([1, 0, 2, 4, 5, 6], whole);
            assert_eq!(s.drop_port[..6], [11, 0, 3 + 2, 4, 25, 36], "pass {pass}");
        }
        (s.drop_port[0], s.drop_port[4], s.drop_port[5]) = (10, 20, 30);
        s.set_subnet_drops([2, 1, 2, 4, 5, 9], whole);
        assert_eq!(s.drop_port[..6], [12, 1, 5, 4, 25, 39], "only what is new adds on the delta ports");
        assert_eq!(s.drop_port[6], 0, "7251 is the management server's own (A1.10)");
    }

    #[test]
    fn the_reason_is_logged_at_most_once_per_second_per_port_and_reason_b11_1() {
        let mut d = DropReasons::<2>::new();
        assert_eq!(d.step(0, 0, 0), None, "nothing discarded");
        assert_eq!(d.step(0, 3, 10), Some(3));
        assert_eq!(d.step(0, 5, 500), None, "within the second: held");
        assert_eq!(d.step(1, 1, 500), Some(1), "another reason has its own second");
        assert_eq!(d.step(0, 5, 1009), None);
        assert_eq!(d.step(0, 5, 1010), Some(2), "the held ones in the next line");
        assert_eq!(d.step(0, 5, 5000), None, "nothing new: no line");
        assert_eq!(d.step(0, 6, 5001), Some(1));
        // Time stepping back (now before the last line, T-A1-85's panic): held, no panic.
        assert_eq!(d.step(0, 9, 4000), None, "now < then: within the second");
        assert_eq!(d.step(0, 9, 6002), Some(3));
    }

    #[test]
    fn multicast_sources_are_broadcast_ones_and_a_reply_may_fill_its_buffer_item_22() {
        // A1.10: no answer to a multicast (224.0.0.0/4 and above) or broadcast source; 223.x is
        // an ordinary address.
        let (own, mask) = ([192, 168, 1, 20], [255, 255, 255, 0]);
        assert!(is_broadcast_source([224, 0, 0, 1], own, mask));
        assert!(!is_broadcast_source([223, 255, 255, 1], own, mask));
        // A payload exactly the size of the reply buffer is copied; one byte more is TooLarge.
        let mut p = [0u8; 4];
        assert_eq!(copy(&mut p, &[1, 2, 3, 4]), (Status::Ok, 4));
        assert_eq!(copy(&mut p, &[1, 2, 3, 4, 5]), (Status::TooLarge, 0));
        // GET_CONFIG with a stored configuration it cannot decode: given back as it is when it
        // fits exactly, not at all when it does not.
        let stored = [11u8, 4, 1, 2, 3, 4]; // an allow list of 4 bytes: not a multiple of 5
        let mut p = [0u8; 6];
        assert_eq!(write::config_reply(&stored, &mut p), Some(6));
        assert_eq!(&p, &stored);
        assert_eq!(write::config_reply(&stored, &mut [0u8; 5]), None);
    }
}
