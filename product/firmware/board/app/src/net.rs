// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Milestone F2: CH394 on SPI6, IP configuration, G7250-P2 discovery on port 1024.
//!
//! Pins and bus: [HIS] HIS 40 (SCK PG13, MISO PG12, MOSI PG14, AF5, mode 0; CS# PG15; RST# PB5;
//! INT# PC13, not used yet: the driver polls). Sockets: spec Table B2-1; socket 0 is port 1024.
//! Socket 7 (the management socket, port 7251) is used for DHCP at power-on, before the P2
//! sockets are opened, and borrowed for each later exchange, at most 2 s (A1.11; 0041).

use embassy_stm32::gpio::{Input, Level, Output, Pull, Speed};
use embassy_stm32::mode::Async;
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::spi::{ErrorType, Operation, SpiBus, SpiDevice};
use g7250_board::println;
use g7250_ch394::{Ch394, Error as ChError};
use g7250_proto::discovery::{self, Action1024, Identity, Status};
use g7250_proto::netcfg::{self, Ip, Mode, NetConfig, Source};
use g7250_proto::ratelimit::RateLimit;
use g7250_proto::dhcp;
use g7250_proto::ipv4ll;
use g7250_proto::mgmt as m;
use g7250_radio::dhcp_client::{Action as DhcpAction, Client as DhcpClient, Take, TakeGate};
use g7250_radio::mgmt::{Ctx, Server};

// DMA rule for later (RM0468): SPI6 is in the D3 domain and can use only the BDMA, which reaches
// only D3 memory. When this driver moves from blocking transfers to DMA, its buffers MUST be in
// SRAM4 (0x38000000, section `.sram4` of memory-slot-*.x), never in AXI or D2 SRAM (transfer
// error) and never in the Backup SRAM at 0x38800000 ([HIS] HIS 15 rule 4).

/// SPI clock. [HIS] HIS 40 (`6e2208a`): the CH394 takes up to 62 MHz in mode 0 or 3 (datasheet,
/// VERIFIED), but about 17 MHz seen on the board link (MEDIUM) is the safe bound until the link
/// is measured (P-NET-1). SPI6 kernel clock is PCLK4 = 64 MHz here; 64 / 4 = 16 MHz.
const SPI_HZ: u32 = 16_000_000;
// The DDC0 slot's budget (ddc::DDC0_PER_SLOT, PACKET_SPI_US) assumes SPI6 at least this fast.
const _: () = assert!(SPI_HZ as u64 >= g7250_radio::ddc::SPI_HZ);
const SOCK_DISCOVERY: u8 = 0;
/// An effect that acts after the reply (A1.6, A1.9), without the store payloads of
/// [`g7250_radio::mgmt::Effect`]: a few bytes, where an effect is 1 KB, so that the net task's
/// future does not hold one across the awaits of the network change and the reset
/// (board/check-stack.py: the future is built on the stack at the spawn).
enum Later {
    ApplyNetwork,
    /// A commanded reset, a factory reset included.
    Reset(g7250_radio::mgmt::Reason),
    UpdateStarted,
}

impl Later {
    /// The effects that mgmt_init::apply_stored hands back for after the reply.
    fn of(e: g7250_radio::mgmt::Effect) -> Option<Later> {
        use g7250_radio::mgmt::Effect;
        match e {
            Effect::ApplyNetwork => Some(Later::ApplyNetwork),
            Effect::Restart(r) => Some(Later::Reset(r)),
            Effect::FactoryReset => Some(Later::Reset(g7250_radio::mgmt::Reason::FactoryReset)),
            Effect::UpdateStarted => Some(Later::UpdateStarted),
            _ => None,
        }
    }
}

/// Log each compaction since the last call with its cause: `store: compaction (<cause>)` (A1.7;
/// 0104 point 2).
fn log_compactions(mgmt: &mut crate::mgmt_init::MgmtInit, server: &mut Server<g7250_board::logmem::Mem>) {
    while let Some(c) = mgmt.store.as_mut().and_then(|s| s.take_compaction()) {
        println!("net: {}", c.line());
        server.log.push(crate::now_ms(), format_args!("{}", c.line()));
    }
    if let Some(k) = mgmt.store.as_mut().map(|s| s.take_lost_compactions()).filter(|&k| k > 0) {
        println!("net: store: compaction (and {} more)", k);
        server.log.push(crate::now_ms(), format_args!("store: compaction (and {k} more)"));
    }
}

/// P2's log entries since the last pass (A1.7): a port asked onto the management port (A1.3),
/// a non-default port not honoured (B2.3, Table B7-1), a frequency-encoding mismatch begun or
/// ended (B3.8).
fn p2_notes(p2: &mut crate::p2::P2, server: &mut Server<g7250_board::logmem::Mem>) {
    use crate::p2::note;
    let n = p2.take_notes();
    let now = crate::now_ms();
    if n & note::PORT_CONFLICT != 0
        && let Some(at) = p2.port_conflict()
    {
        server.log.push(now, format_args!("{}", g7250_radio::session::PortConflict(at)));
    }
    if n & note::PORT_NOT_HONOURED != 0 {
        server.log.push(now, format_args!("non-default P2 port not honoured, defaults kept (LINK_STATUS bit 17)"));
    }
    if n & note::ENCODING_MISMATCH != 0 {
        server.log.push(now, format_args!("frequency encoding mismatch: General byte 37 bit 3 vs discovery 21"));
    }
    if n & note::ENCODING_MATCH != 0 {
        server.log.push(now, format_args!("frequency encoding mismatch ended (General byte 37 bit 3 matches)"));
    }
    // A2.4: the takeover entry, at most one per second per pair, in the log READ_LOG reads, the
    // same text as the console line (ek35 on 7b918c61, T-A2-09).
    for (old, new, skipped) in p2.take_takeover_entries() {
        server.log.push(
            now,
            format_args!(
                "p2: takeover: session of {}:{} taken over by {}:{} ({} more takeovers of this pair since the last entry)",
                ip_str(old.0).as_str(),
                old.1,
                ip_str(new.0).as_str(),
                new.1,
                skipped
            ),
        );
    }
}

/// A failed flash operation (error flag, or not done within 2 x t_erase_max) raises
/// INTERNAL_ERROR (class 2) and is logged; every fault entered is logged once (A3.5; A1.7).
fn flash_failures(server: &mut Server<g7250_board::logmem::Mem>) {
    let now = crate::now_ms();
    if let Some(sr) = g7250_board::flash::take_failure() {
        let how = if sr == g7250_board::flash::TIMEOUT {
            "did not end within 2 x t_erase_max"
        } else if sr == g7250_board::flash::READBACK {
            "a programmed word read back different"
        } else {
            "ended with an error flag"
        };
        server.log.push(now, format_args!("flash operation failed: {how} (FLASH_SR1 {sr:#010x})"));
        crate::fault::raise_internal(g7250_safety::fault::internal::FLASH);
    }
    // The emulator DDC0 build (0134 (a) item 3): the FPGA bus gate kept closed without the
    // emulator's identity, once per start.
    #[cfg(feature = "emu-ddc0")]
    if g7250_safety::fpga_gate::closed_for_identity_first() {
        println!("net: TEST {}", g7250_safety::fpga_gate::NO_IDENTITY);
        server.log.push(now, format_args!("TEST {}", g7250_safety::fpga_gate::NO_IDENTITY));
    }
    // The emulator keying build (0129 (a) item 2): a key refused without the emulator's identity.
    #[cfg(feature = "emu-keys")]
    if crate::emu_keys::take_not_keyed() {
        server.log.push(now, format_args!("TEST {}", g7250_safety::emu_keys::NOT_KEYED));
    }
    // Its key and unkey steps in the order taken (T-A3-80; coordinator, 10 Dec), before this
    // pass's fault entries, so the log's order is the order taken.
    #[cfg(feature = "emu-keys")]
    crate::emu_keys::drain_steps(|l| match l {
        g7250_safety::emu_keys::Logged::Step(s) => server.log.push(now, format_args!("TEST emu-keys step: {}", s.name())),
        g7250_safety::emu_keys::Logged::Overflow(n) => server.log.push(now, format_args!("TEST emu-keys step: {} more not logged (queue full)", n)),
    });
    // Its FPGA steps, no-ops with the gate closed (0129 (a); coordinator, 10 Dec), each logged.
    #[cfg(feature = "emu-keys")]
    {
        let n = crate::emu_keys::take_noops();
        for s in crate::emu_keys::Noop::ALL {
            if n & (1 << s as u8) != 0 {
                server.log.push(now, format_args!("TEST emu-keys: {} (simulated: a no-op step, the FPGA gate closed)", s.text()));
            }
        }
    }
    if let Some((sel, per)) = crate::take_spi_clock_refused() {
        server.log.push(now, format_args!("SPI1/SPI2 not brought up: kernel clock mux reads SPI123SEL {sel}, PERSEL {per} (set: 4 per_ck, 0 HSI)"));
    }
    if crate::take_bias_zero_failed() {
        server.log.push(now, format_args!("PA DAC bias 0 write failed (channels 2, 7, 8); PB14 low keeps them at VrefL"));
    }
    if let Some(c) = crate::fault::take_cleared() {
        server.log.push(now, format_args!("fault {c} cleared by the owner (FAULT_CLEAR)"));
    }
    let codes = crate::fault::take_unlogged();
    for c in 1..32u8 {
        if codes & (1 << c) != 0 {
            server.log.push(now, format_args!("fault {} entered (class {}): TX locked until reset, RX goes on", c, g7250_safety::fault::class_of(c)));
            // 0089 (a) point 3: INTERNAL_ERROR names the check that raised it.
            if c == g7250_safety::fault::code::INTERNAL_ERROR
                && let Some(which) = crate::fault::take_internal() {
                    server.log.push(now, format_args!("internal error {which}"));
                }
            if c == g7250_safety::fault::code::TX_PATH_NOT_BLOCKED {
                match crate::fault::detail() {
                    Some(m) => match m.what {
                        g7250_safety::txpath::Comparison::Configuration => server.log.push(now, format_args!("TX path not blocked: P{:?}{} configuration (mode or output register) not the safe state", m.port, m.pin)),
                        g7250_safety::txpath::Comparison::PinLevel => server.log.push(now, format_args!("TX path not blocked: P{:?}{} pin level (input register) not the safe level", m.port, m.pin)),
                        g7250_safety::txpath::Comparison::DacValue(ch) => server.log.push(now, format_args!("TX path not blocked: PA DAC channel {ch} value last written not 0")),
                    },
                    None => server.log.push(now, format_args!("safe state found not held (a non-TX-side safety pin); re-applied")),
                }
            }
        }
    }
}

/// Longest idle sleep of the net loop with no session (INT# wakes it at once): the link check and
/// the trial's 10 s confirmation (tried once a second). The trial's 60 s and the 10 min update
/// abandonment wake it at their own time (0073 point 2).
const IDLE_MAX_MS: u64 = 1000;
/// Record the time of a pass step (the console's load line, step_*_us).
/// The times of the steps within the pass under way (mgmt::LongPass): a pass over
/// mgmt::LONG_PASS_US that is the longest so far gets a console line with its parts (emu's prove55
/// run on 1c2f46b2: busy_pass_max_us 53393 that the step maxima did not explain). Only the net
/// task uses it (thread mode); P2 adds its slot and catch-up through [`pass_part`].
static LONG: embassy_sync::blocking_mutex::Mutex<embassy_sync::blocking_mutex::raw::ThreadModeRawMutex, core::cell::RefCell<g7250_radio::mgmt::LongPass>> =
    embassy_sync::blocking_mutex::Mutex::new(core::cell::RefCell::new(g7250_radio::mgmt::LongPass::new()));

/// Step `i` took `us` in the pass under way (mgmt::LongPass::add).
pub fn pass_part(i: usize, us: u64) {
    LONG.lock(|l| l.borrow_mut().add(i, us));
}

/// A pass starts (mgmt::LongPass::begin).
fn pass_begin() {
    LONG.lock(|l| l.borrow_mut().begin());
}

/// A pass ends, `total_us` long: the console line if it is the longest over 10 ms so far.
fn pass_end(kind: g7250_radio::mgmt::PassKind, total_us: u64) {
    crate::wakes::count(crate::wakes::Net::PassUs, total_us);
    if let Some(line) = LONG.lock(|l| l.borrow_mut().end(kind, total_us)) {
        println!("net: {}", line);
    }
}

/// The step maxima P2 keeps itself, into the load line's array.
fn p2_steps(steps: &mut [u64; g7250_radio::mgmt::STEPS], p2: &crate::p2::P2) {
    steps[9] = p2.max_events_us;
    steps[10] = p2.max_send_us;
    steps[g7250_radio::mgmt::STEP_SLOT] = p2.max_slot_us;
    steps[g7250_radio::mgmt::STEP_CATCHUP] = p2.max_catchup_us;
    steps[g7250_radio::mgmt::STEP_STATUS_KEYED] = p2.max_status_keyed_us;
}

/// Just before a deliberate restart: the step maxima that rose since the last load line, on one
/// short line (mgmt::RisenSteps; emu on T-A1-94), so that a long pass right before the restart
/// is seen. The commanded reset's flush sends it. Out of line: four callers.
#[inline(never)]
fn steps_before_reset(steps: &mut [u64; g7250_radio::mgmt::STEPS], printed: &[u64; g7250_radio::mgmt::STEPS], p2: &crate::p2::P2) {
    p2_steps(steps, p2);
    if let Some(l) = (g7250_radio::mgmt::RisenSteps { now: steps, printed, wdg_gap_max_ms: crate::update::watchdog_gap_max_ms() as u64 }).line() {
        println!("net: {}", l);
    }
}

/// Not inlined (21 places, about 107 bytes each; the flash budget).
#[inline(never)]
fn step(steps: &mut [u64; g7250_radio::mgmt::STEPS], i: usize, t: Instant) {
    step_us(steps, i, crate::since(t).as_micros());
}

/// [`step`] with the time given, µs.
// Out of line (the flash budget; paired with 0152 (a) and (b1), openg7250's (a) on f3857a77).
#[inline(never)]
fn step_us(steps: &mut [u64; g7250_radio::mgmt::STEPS], i: usize, us: u64) {
    steps[i] = steps[i].max(us);
    pass_part(i, us);
    // The tick, a management request and a DUC I&Q datagram also by the second (the load line's
    // tick_us_ps, mgmt_us_ps, duc_iq_us_ps; wakes::Net).
    match i {
        0 | 11 | g7250_radio::mgmt::STEP_TICK_KEY | g7250_radio::mgmt::STEP_TICK_LIMITS => crate::wakes::count(crate::wakes::Net::TickUs, us),
        5 | g7250_radio::mgmt::STEP_DUC_HANDLE => crate::wakes::count(crate::wakes::Net::DucIqUs, us),
        8 => crate::wakes::count(crate::wakes::Net::MgmtUs, us),
        _ => {}
    }
}

/// The console's load line (mgmt::LoadReport), the same bytes as one `println!`: formatted into
/// one buffer in parts of mgmt::LOAD_PART_FIELDS fields and written to the console whole, so no
/// other line comes inside it. Keyed beside a DUC stream a check (read_hp) runs between the parts
/// (0152 (a): no step keeps 1029 waiting over about 1 ms; emu's count on 660a2a4e: a 1029 datagram
/// dropped 2.5 ms after the keyed line printed in one stretch). Out of line: the buffer
/// (mgmt::LOAD_LINE_MAX bytes) is on the stack only while it runs.
#[inline(never)]
fn load_line(chip: &mut Chip, p2: &mut crate::p2::P2, rx: &mut [u8], held: &mut DucHeld, hp_rx: &mut u64, steps: &mut [u64; g7250_radio::mgmt::STEPS], stats: &g7250_radio::mgmt::Stats) {
    use g7250_radio::mgmt::{LoadReport, LOAD_FIELDS, LOAD_PART_FIELDS};
    let mut line = LineBuf { b: [0; g7250_radio::mgmt::LOAD_LINE_MAX], n: 0 };
    let _ = core::fmt::Write::write_str(&mut line, "net: ");
    let mut from = 0;
    while from < LOAD_FIELDS {
        let _ = LoadReport(stats).write_part(&mut line, from, from + LOAD_PART_FIELDS);
        from += LOAD_PART_FIELDS;
        if from < LOAD_FIELDS && p2.keyed_beside_duc() {
            read_hp(chip, p2, rx, held, hp_rx, steps);
        }
    }
    g7250_board::console::write_bytes(&line.b[..line.n]);
    g7250_board::console::write_bytes(b"\r\n");
}

/// The load line's buffer: text appended while it fits, a part that would not fit left out whole
/// (the line at its longest fits, mgmt::LOAD_LINE_MAX; a host test pins it). Smaller than
/// heapless::String's writer (the flash budget).
struct LineBuf {
    b: [u8; g7250_radio::mgmt::LOAD_LINE_MAX],
    n: usize,
}

impl core::fmt::Write for LineBuf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.n + s.len();
        let dst = self.b.get_mut(self.n..end).ok_or(core::fmt::Error)?;
        dst.copy_from_slice(s.as_bytes());
        self.n = end;
        Ok(())
    }
}

/// Read and handle what the High Priority socket holds (up to two packets, Table B2-2), only
/// the parsed bytes over SPI. Called at the start of every pass and after every step that can
/// take long (each tick, DHCP, a General packet, a management request), so that 1027 is read
/// between any two of them (0054; T-B5-20). Returns true if a packet was handled.
/// Whether the High Priority socket may be read now (B5.1a; session::SetupFirst): while no
/// session runs, not before the set-up sockets 1024, 1025 and 1026 are empty, for at most
/// SETUP_FIRST_MS. The chip is asked only while no session runs.
fn hp_may_read(chip: &mut Chip, p2: &mut crate::p2::P2) -> bool {
    let session = p2.session.running();
    let mask = (1 << crate::p2::S1024) | (1 << crate::p2::S1025) | (1 << crate::p2::S1026);
    let pending = !session && chip.rx_pending(mask).is_ok_and(|m| m != 0);
    p2.setup_first.hp_now(session, pending, crate::now_ms())
}

/// A check of the High Priority socket, and of the DUC I&Q socket with it: 1027 emptied
/// ([`read_1027`]), then what 1029 holds, one datagram at a time with 1027 checked again after
/// each (at most one datagram between two checks of 1027, 0054). Every stretch of the loop that
/// checks 1027 (a management request, a DHCP exchange, a late record, the pass's end) so reads
/// 1029 as often (B10.7 "DUC I&Q bursts", 0141: 1029 read at least every 2 ms, keyed or not;
/// a management request's handling alone could otherwise leave it unread for longer).
fn read_hp(chip: &mut Chip, p2: &mut crate::p2::P2, rx: &mut [u8], held: &mut DucHeld, hp_rx: &mut u64, steps: &mut [u64; g7250_radio::mgmt::STEPS]) -> bool {
    read_hp_drained(chip, p2, rx, held, hp_rx, steps).0
}

/// [`read_hp`], and whether the DDC0 slot may follow it (B10.7 "DDC0 beside a DUC stream";
/// 0142):
/// - Keyed beside a DUC stream (1029 first, 0141's figures): only when it ended on a check that
///   found 1029 empty (not on its two-datagram cap or an error); 1027 was checked right before
///   that check, so both sockets were just found empty, whatever the check read before (0054
///   item 2, 0141 item 2; ddc::DDC0_PER_SLOT). A check that read DUC I&Q and then found 1029
///   empty leaves the slot the same stretch as one that read nothing (emu's 0142 runs, ek45 on
///   8f62d9e2: with "read nothing" DDC0 starved, 895 of about 5800 packets at 48 kS/s).
/// - DDC0 first (P2::ddc0_first: DDC0 runs, not keyed beside a DUC stream; item 2): always. 1029
///   is read as the budget allows: one datagram per check at most, none while a DDC0 packet's
///   worth waits, so 1027 is checked again after at most one datagram and the slot follows (a
///   1027 packet waits at most a 1029 read or the slot and its own read; T-B5-25 with packets
///   10 ms apart). A DUC packet the CH394 then drops is no fault (gap_1029 only).
fn read_hp_drained(chip: &mut Chip, p2: &mut crate::p2::P2, rx: &mut [u8], held: &mut DucHeld, hp_rx: &mut u64, steps: &mut [u64; g7250_radio::mgmt::STEPS]) -> (bool, bool) {
    crate::wakes::count(crate::wakes::Net::Checks, 1);
    // `last`: whether the latest check of 1027 handled a packet. The DDC0 slot follows only a
    // check that found 1027 empty (0054 item 2; emu's F3 on 9e0edb2e: with no DUC stream a check
    // that handled two High Priority packets, then a slot, held 1027 for over 2 ms).
    // The safety tick at this check once due (check_ticked).
    let mut last = check_ticked(chip, p2, rx, hp_rx, steps);
    let mut any = last;
    let first = p2.ddc0_first();
    // DDC0 first (0142 item 2): the slot after every check that leaves a DDC0 packet waiting,
    // wherever the check stands (after the tick, a management request, DHCP, a P2 entry), and
    // 1027 again right after it: the slot follows the bus, not the pass (emu's T-B10-55 run on
    // 1c2f46b2: two slots per pass sent one packet per 4.3 ms at 192 kS/s). Beside a DUC stream
    // it sends up to ddc::DDC0_PER_SLOT_BESIDE_DUC packets (1027 within 10 ms; spec 4358a9a0),
    // else one (P2::ddc0_slot).
    // Only after a check that found 1027 empty: once more if the last one handled packets, and
    // no slot at this check if that one did too (the next check takes it).
    if first && p2.ddc0_backlog() {
        if last {
            last = read_1027(chip, p2, rx, hp_rx, steps);
            any |= last;
        }
        if !last {
            p2.ddc0_slot(chip);
            last = read_1027(chip, p2, rx, hp_rx, steps);
            any |= last;
        }
    }
    let duc_max = if !first {
        HP_DUC_PER_PASS
    } else if p2.ddc0_backlog() {
        // 1029 left unread: a datagram held there keeps a running DUC stream alive (0143 item 1).
        p2.duc_check_held(chip, crate::now_ms());
        0
    } else {
        1
    };
    // Item 3 (gate review 172): keyed beside a DUC stream, each datagram's data comes in by BDMA
    // while the datagram before is handled (DucHeld); otherwise read and handled in turn. A held
    // datagram is handled before any 1029 read that does not overlap, so they go in order.
    let overlap = duc_overlap(p2, first);
    if !overlap {
        duc_flush(chip, p2, held, steps);
    }
    for _ in 0..duc_max {
        // Keyed: the 1 ms status packet first, as before every entry of the pass (B9.4).
        p2.status_keyed(chip);
        let t = crate::now();
        let want = duc_want(p2, rx.len());
        let whole = want == rx.len();
        if overlap {
            // The window, inside the arm that holds the read: `pending` holds the chip, so
            // nothing there reaches the CH394, and only the CPU's handling of the datagram before
            // runs (P2::duc_iq_cpu; layout guard). The longer time from the data to RX_RD and
            // RECV is not bounded by HIS 40 or the datasheet, nor said to matter (the receive
            // flow is host-paced): MEDIUM, an absent bound; checked on the radio
            // (docs/ddc0-bring-up.md section 8; gate review 172 C1). What it gives goes out with
            // no borrow, so the chip is free again after the match.
            let mut out = None;
            let mut drained = false;
            match chip.udp_recv_start(crate::p2::S1029, want) {
                Ok(Some(pending)) => {
                    let h = crate::now();
                    let (handled, notice) = held.handle_cpu(p2);
                    let handled_us = crate::since(h).as_micros();
                    // The data into the held buffer, now free: its datagram was handled above.
                    let r = pending.finish(&mut held.data);
                    out = Some((r.map_err(|_| ()), handled, handled_us, notice));
                }
                Ok(None) => drained = true,
                Err(_) => {}
            }
            // Drained (as below), or a failed start: the held datagram is handled now (no read
            // to overlap).
            let Some((r, handled, handled_us, notice)) = out else {
                duc_flush(chip, p2, held, steps);
                if drained {
                    return (any, !first || !last);
                }
                break;
            };
            if let Some(from) = notice {
                p2.duc_old_owner(chip, from, crate::now_ms());
            }
            if handled {
                step_us(steps, g7250_radio::mgmt::STEP_DUC_HANDLE, handled_us);
            }
            match r {
                Ok(d) => held.hold(d, want, whole),
                Err(_) => break,
            }
            // The read (step 5) without the handling inside it, so that the long-pass line's
            // parts still add up to the pass.
            step_us(steps, 5, crate::since(t).as_micros().saturating_sub(handled_us));
        } else {
            let d = match chip.udp_recv(crate::p2::S1029, &mut rx[..want]) {
                Ok(Some(d)) => d,
                // Drained: keyed beside a DUC stream, 1029 found empty; DDC0 first, the last
                // check of 1027 found it empty too, so the caller's slot follows an empty check.
                Ok(None) => return (any, !first || !last),
                Err(_) => break,
            };
            let d = duc_whole(rx, want, d);
            // The read (step 5), then its handling (STEP_DUC_HANDLE): proposal item 4a on emu's
            // prove run on 3e99a61f (keyed, 1.74 ms a datagram).
            step(steps, 5, t);
            let t = crate::now();
            // DUC I&Q (B10.7): the FIFO, or discarded whole and counted.
            p2.duc_iq(chip, (d.src_ip, d.src_port), &rx[..d.len], whole, crate::now_ms());
            step(steps, g7250_radio::mgmt::STEP_DUC_HANDLE, t);
        }
        any = true;
        // A tick point after each datagram too: two, about 1 ms each, ran back to back with none
        // (gate on T-A3-76, 0153 (a)).
        last = check_ticked(chip, p2, rx, hp_rx, steps);
        any |= last;
        // Keyed: a DDC0 slot of one packet in the DUC's slack, right after this read and check
        // (0145 (c): the FIFO at least 5 ms ahead, 1029's 2 ms bound kept; T-B10-58).
        if !first && p2.keyed_slot_ok() {
            p2.ddc0_slot(chip);
            last = read_1027(chip, p2, rx, hp_rx, steps);
            any |= last;
        }
    }
    (any, first && !last)
}

/// The bytes of a 1029 datagram read over SPI: while TX is not armed (P2::duc_header_only) the
/// sequence number alone (session::DUC_DISCARD_BYTES), for the owner check, the gap counter
/// (B11.6) and the counts, the chip moving past the rest as for 1027 (0054); from the arm on the
/// whole datagram (B10.7 "DDC0 beside a DUC stream" item 3; 0142). P2::duc_iq takes the samples
/// only from a whole one.
/// Item 3's switch (gate review 172): the build feature `duc-read-blocking` reads every DUC I&Q
/// datagram and then handles it, as before, with no overlap.
pub const DUC_READ_OVERLAP: bool = !cfg!(feature = "duc-read-blocking");

/// Whether read_hp_drained overlaps a 1029 read with the handling of the datagram before (item
/// 3): keyed beside a DUC stream only (DDC0 not first), where the DUC I&Q is CPU-bound at 192.
fn duc_overlap(p2: &crate::p2::P2, first: bool) -> bool {
    DUC_READ_OVERLAP && !first && p2.keyed_beside_duc()
}

/// A DUC I&Q datagram read in full by an overlapped read and not yet handled (item 3): handled in
/// the next read's window, or by [`duc_flush`] before anything else reads 1029 and before the net
/// task sleeps. Owned by the net task (a local of `run`), passed down as `rx` is.
pub struct DucHeld {
    data: [u8; g7250_radio::duc_fifo::PACKET_LEN],
    /// The datagram: its source, the bytes in `data`, and whether it was read whole.
    d: Option<(g7250_radio::session::Addr, usize, bool)>,
}

impl DucHeld {
    fn new() -> Self {
        DucHeld { data: [0; g7250_radio::duc_fifo::PACKET_LEN], d: None }
    }

    /// The datagram just read into `data` (as duc_whole keeps its length).
    fn hold(&mut self, d: g7250_ch394::Datagram, want: usize, whole: bool) {
        let d = duc_whole(&mut self.data, want, d);
        self.d = Some(((d.src_ip, d.src_port), d.len, whole));
    }

    /// The held datagram handled by the CPU alone (P2::duc_iq_cpu): whether one was, and the
    /// source of an old-owner notice to send once the chip is free.
    fn handle_cpu(&mut self, p2: &mut crate::p2::P2) -> (bool, Option<g7250_radio::session::Addr>) {
        let Some((from, len, whole)) = self.d.take() else { return (false, None) };
        let notice = p2.duc_iq_cpu(from, &self.data[..len], whole, crate::now_ms());
        (true, notice.then_some(from))
    }
}

/// The held datagram, if any, handled now, its old-owner notice sent (item 3).
fn duc_flush(chip: &mut Chip, p2: &mut crate::p2::P2, held: &mut DucHeld, steps: &mut [u64; g7250_radio::mgmt::STEPS]) {
    let t = crate::now();
    let (handled, notice) = held.handle_cpu(p2);
    if let Some(from) = notice {
        p2.duc_old_owner(chip, from, crate::now_ms());
    }
    if handled {
        step(steps, g7250_radio::mgmt::STEP_DUC_HANDLE, t);
    }
}

/// A sleep's deadline, brought forward to the safety wake and a key's settle end
/// (P2::sleep_bound_us): the main sleep, the DHCP borrow's, a management reply's 1 ms wait for its
/// events and the receive error pause (T-A3-76 on 987f7d80: the DHCP borrow's sleep took none;
/// gate 531 N1: the reply's wait).
#[inline(never)]
fn sleep_bound(p2: &crate::p2::P2, due: Instant) -> Instant {
    Instant::from_micros(p2.sleep_bound_us(due.as_micros(), crate::now().as_micros()))
}

fn duc_want(p2: &crate::p2::P2, all: usize) -> usize {
    if p2.duc_header_only() { g7250_radio::session::DUC_DISCARD_BYTES.min(all) } else { all }
}

/// A 1029 datagram read in part ([`duc_want`]) keeps its length: the rest of the buffer up to it
/// is zeroed, as for 1027, so P2::duc_iq's length check (B11.3) sees the datagram's own length.
fn duc_whole(rx: &mut [u8], want: usize, mut d: g7250_ch394::Datagram) -> g7250_ch394::Datagram {
    if d.truncated > 0 && want < rx.len() {
        let full = (d.len + d.truncated).min(rx.len());
        rx[d.len..full].fill(0);
        d.truncated -= full - d.len;
        d.len = full;
    }
    d
}

/// A check of 1027 and the safety tick at it once due (P2::safety_tick_due): tick_key, 1027,
/// tick_limits, 1027 again. Whether any of its reads handled a datagram. At a check's start
/// (read_hp_drained) and after each 1029 datagram, the parts that can run back to back for
/// longer than t_step (two datagrams of about 1 ms each; gate on T-A3-76, 0153 (a)), not at
/// every check of 1027: the due test there cost the DDC0 path at 192 kS/s its share (emu's
/// T-B10-56 and -57 on f43176d2: 19.2 % against 0149's 18 %).
/// The tick from any check (A3.10; T-A3-81): the keyed timeout and the limits of Table A3-2 keep
/// their times whatever the pass's length (emu's proving rerun on 9e0edb2e: keyed passes of 48 to
/// 62 ms, the tick once a pass).
fn check_ticked(chip: &mut Chip, p2: &mut crate::p2::P2, rx: &mut [u8], hp_rx: &mut u64, steps: &mut [u64; g7250_radio::mgmt::STEPS]) -> bool {
    let a = read_1027(chip, p2, rx, hp_rx, steps);
    let t = crate::now();
    if !p2.safety_tick_due(t.as_micros()) {
        return a;
    }
    p2.tick_key(chip, crate::now_ms());
    step(steps, g7250_radio::mgmt::STEP_TICK_KEY, t);
    let b = read_1027(chip, p2, rx, hp_rx, steps);
    let t = crate::now();
    p2.tick_limits(chip, crate::now_ms());
    step(steps, g7250_radio::mgmt::STEP_TICK_LIMITS, t);
    let c = read_1027(chip, p2, rx, hp_rx, steps);
    a | b | c
}

/// The High Priority socket emptied (two datagrams at most, what its 4 KiB holds): a check of
/// 1027, the status packet first if due.
fn read_1027(chip: &mut Chip, p2: &mut crate::p2::P2, rx: &mut [u8], hp_rx: &mut u64, steps: &mut [u64; g7250_radio::mgmt::STEPS]) -> bool {
    let mut any = false;
    // Unkeyed, the status packet at every check once due (B9.4; P2::status_check). Keyed too
    // (T-B9-01, 0139: no keyed gap over 2 ms; emu's dedd9601 count: 2.276 ms): every check of
    // 1027 is a status check, so the tick's parts and a DDC0 slot, each followed by a check, no
    // longer run back to back without one.
    p2.status_check(chip);
    p2.status_keyed(chip);
    // Every call is a check of 1027, whether or not a datagram waits (0054; GET_STATS hp_gap_max_us).
    // The stretch counts against the bound in force: 10 ms beside a DUC stream (0143), else 2 ms.
    let now = crate::now();
    let beside = p2.duc_stream_running(now.as_millis());
    p2.hp_gap.check_beside(now.as_micros(), p2.session.running(), beside);
    for _ in 0..HP_DUC_PER_PASS {
        if !hp_may_read(chip, p2) {
            break;
        }
        // The arrival's stamp (B10.5: the keyed timeout counts from the packet's arrival, spec
        // c2232be0; T-A3-81): taken right after Sn_RX_RSR shows the datagram, the earliest moment
        // the firmware knows it is there, never before it. Taken before the read, as it was, an
        // interrupt or a bus wait between the stamp and the read (EXTI15_10 up to DL1's 750 us,
        // the bus for the transfer before it) let a datagram that arrived meanwhile carry a time
        // from before its arrival: the keyed timeout 0.7 ms early (emu's f82g on 040ac513, KT
        // 100). Late side: the stamp follows the arrival by at most the wait before this read
        // and the RSR read itself (about 0.8 ms worst, behind a 1029 datagram's transfer), with
        // the preemption on top, well inside KT + 10 ms.
        if !chip.rx_pending(1 << crate::p2::S1027).is_ok_and(|m| m != 0) {
            break;
        }
        let t = crate::now();
        let want = g7250_radio::session::HP_BYTES_USED.min(rx.len());
        // Byte 1443 alone once P-RF-4 is set (session::HP_TAIL; 0101), not the bytes between.
        let mut tail = [0u8; 1];
        let (tail_at, tail) = match g7250_radio::session::HP_TAIL {
            Some(t) => (t, &mut tail[..]),
            None => (0, &mut tail[..0]),
        };
        let Ok(Some((mut d, got_tail))) = chip.udp_recv_tail(crate::p2::S1027, &mut rx[..want], tail_at, tail) else { break };
        if d.truncated > 0 {
            let full = (d.len + d.truncated).min(rx.len());
            rx[d.len..full].fill(0);
            d.len = full;
        }
        if got_tail && tail_at < d.len {
            rx[tail_at] = tail[0];
        }
        *hp_rx += 1;
        // Stamped at `t`, right after Sn_RX_RSR showed it (above), not after the whole read.
        p2.cnc(chip, (d.src_ip, d.src_port), g7250_radio::session::CnC::HighPriority, &rx[..d.len], t.as_millis());
        step(steps, 2, t);
        any = true;
    }
    any
}

/// The most datagrams read from the High Priority socket per check: what its 4 KiB holds (two
/// 1452-byte packets), so that each check empties it (T-B5-20; session::HP_DUC_PER_PASS).
const HP_DUC_PER_PASS: usize = g7250_radio::session::HP_DUC_PER_PASS;
const _: () = assert!(g7250_radio::session::RX_BUF == 1444);
/// Socket receive and transmit buffers, KiB, sockets 0-7 = ports 1024, 1025, 1026, 1027, 1029,
/// 1035, 7250, 7251 (from 0004 "CH394Q buffer split", B2.3; the normative split goes to part B).
/// - 1027 (High Priority) receives 4 KiB: two packets back to back (a stop and a new run,
///   2 x 1452 bytes) both fit (T-B10-L13).
/// - 1029 (DUC I&Q) receives 4 KiB, two packets: the FIFO of B10.7 and B11.7 is the firmware's
///   (20 packets, P-TIM-2); the chip only holds packets until the next read.
/// - 1024 receives 1 KiB (discovery and General packets are 60 bytes); 7251 receives 2 KiB
///   (requests up to 1000 bytes) and sends 2 KiB (replies up to 1400 bytes).
/// - 1027 sends 2 KiB: wideband data from M2 (1028-byte packets, 0036); 1026 sends nothing
///   (no microphone stream in v1.0, 0031); 7250 sends 2 KiB (one register packet of up to
///   1444 bytes at a time: a send waits for the previous one on the same socket).
///
/// Table B2-2 (0053), from g7250_proto::sockets, which checks the powers of two and the
/// 16 + 16 KB and is host-tested against the table (B2.3-m).
///
/// Every size is a power of two: the socket pointers are 16 bit and wrap at 65536, and the
/// datasheet does not say how a wrap maps onto a buffer whose size does not divide 65536
/// ([CH394] 7.2.12-13 only bound the sizes).
const BUF_RX_KIB: [u8; 8] = g7250_proto::sockets::RX_KB;
const BUF_TX_KIB: [u8; 8] = g7250_proto::sockets::TX_KB;
const SOCK_MGMT: u8 = crate::p2::S7251;

/// SPI device over the HAL bus with a GPIO chip select.
///
/// Every operation runs full duplex: one frame received for every frame sent. RM0468: the SPI6
/// receive FIFO holds only a few frames, and in full-duplex mode a frame that arrives while it is
/// full sets OVR. The HAL's `write` sends without reading back (it leaves OVR set on purpose),
/// so a write followed by a read in one chip-select failed with `Overrun` (first emulator run,
/// 2026-11-21: "cannot open port 1024 (Spi(Overrun))"). Writes therefore go through
/// `transfer_in_place` on a copy, reads send zeros, and OVR is cleared before each transaction
/// and after an error.
pub struct CsDevice<'d> {
    bus: Spi<'d, Async, spi::mode::Master>,
    cs: Output<'d>,
    /// A write's BDMA transfer left going out ([`g7250_ch394::DeferredWrite`]): its future in
    /// [`DEFERRED`], polled and dropped through these. The chip select stays low until it ends.
    /// That future holds `&mut bus` with its lifetime erased, so while this is Some the
    /// CsDevice must not move or drop: it lives in the net task's Ch394 for the whole run (never
    /// moved after the first send), and Drop finishes the transfer first (fw-m2's I1).
    deferred: Option<Deferred>,
    /// A read's BDMA transfer left coming in ([`g7250_ch394::DeferredRead`]; item 3), kept in
    /// `deferred` as a write is: what became of it.
    reading: Option<Reading>,
    /// When the kept transfer started (the 32-bit microsecond clock) and its length: its bound
    /// (g7250_radio::ddc::dma_overdue; emu's b609d, openg7250's go).
    kept_at: u32,
    kept_len: usize,
}

/// A read [`g7250_ch394::DeferredRead::start_read`] left coming in (fw-m4's item 3; gate review
/// 172): its bytes go into SPI6_DMA, and [`g7250_ch394::DeferredRead::finish_read`] copies them out.
#[derive(Clone, Copy)]
enum Reading {
    /// Still coming in: its future is the one in `deferred`. The length.
    Coming(usize),
    /// Ended and closed at its first poll; the bytes in SPI6_DMA. The length and the result.
    Ended(usize, Result<(), spi::Error>),
    /// Ended by another transaction first ([`g7250_ch394::DeferredWrite::finish_write`]), which
    /// may reuse SPI6_DMA: the bytes are gone. RecvPending holds the driver, so this does not
    /// happen in the firmware; finish_read then fails and the datagram stays in the chip.
    Lost,
}

impl Drop for CsDevice<'_> {
    fn drop(&mut self) {
        // The kept future borrows the bus: it ends before the bus goes (fw-m2's I1).
        let _ = g7250_ch394::DeferredWrite::finish_write(self);
    }
}

/// How to poll and drop the future in [`DEFERRED`] (its type is erased there).
struct Deferred {
    poll: unsafe fn(*mut u8) -> core::task::Poll<Result<(), spi::Error>>,
    drop: unsafe fn(*mut u8),
}

/// Room for one SPI6 transfer future, kept past the call that started it (fw-m4's item (a)).
const DEFERRED_BYTES: usize = 512;
#[repr(C, align(8))]
struct DeferredSlot([u8; DEFERRED_BYTES]);
static mut DEFERRED: core::mem::MaybeUninit<DeferredSlot> = core::mem::MaybeUninit::uninit();

/// One poll of the future of type `F` in [`DEFERRED`], with a waker that does nothing: the
/// caller polls again until it is ready, as `embassy_futures::block_on` does.
///
/// # Safety
/// `p` holds a live `F`, not moved since it was put there.
unsafe fn poll_deferred<F: core::future::Future<Output = Result<(), spi::Error>>>(p: *mut u8) -> core::task::Poll<Result<(), spi::Error>> {
    let mut cx = core::task::Context::from_waker(core::task::Waker::noop());
    // SAFETY: as for this function; the slot is static, so the future is never moved.
    unsafe { core::pin::Pin::new_unchecked(&mut *(p as *mut F)) }.poll(&mut cx)
}

/// # Safety
/// `p` holds a live `F`; it is dropped here and must not be used again.
unsafe fn drop_deferred<F>(p: *mut u8) {
    // SAFETY: as for this function.
    unsafe { core::ptr::drop_in_place(p as *mut F) }
}

/// Transfers of at least this many bytes go by BDMA; shorter ones (command headers, register
/// accesses) by the CPU, where the DMA set-up would cost more than it saves.
const DMA_MIN: usize = 32;
/// The BDMA buffer: SPI6 is in D3 and its BDMA reaches only SRAM4 (RM0468), so the bytes of a
/// transfer are copied through this buffer in section `.sram4` (memory-slot-*.x). The data cache
/// is off, so no cache maintenance is needed around it.
const DMA_BUF: usize = 1536;
#[unsafe(link_section = ".sram4")]
static mut SPI6_DMA: core::mem::MaybeUninit<[u8; DMA_BUF]> = core::mem::MaybeUninit::uninit();

// A stuck read and the pause after it stay inside the DRDY ring (RING_TICKS tick gaps; fw-m2's H2).
const _: () = assert!(g7250_radio::ddc::CHIP_POLL_LIMIT as u64 * g7250_radio::ddc::CHIP_ACCESS_US / 1000 + g7250_ch394::RECV_STUCK_PAUSE_MS <= g7250_radio::ddc::TICK_MS * g7250_radio::ddc::RING_TICKS);
// Even 100 stuck accesses in a row (each CHIP_POLL_LIMIT reads) end well inside the watchdog.
const _: () = assert!(g7250_radio::ddc::CHIP_POLL_LIMIT as u64 * g7250_radio::ddc::CHIP_ACCESS_US * 100 < g7250_board::wdg::TIMEOUT_MS as u64 * 1000);

embassy_stm32::bind_interrupts!(struct Spi6DmaIrqs {
    BDMA_CHANNEL0 => embassy_stm32::dma::InterruptHandler<embassy_stm32::peripherals::BDMA_CH0>;
    BDMA_CHANNEL1 => embassy_stm32::dma::InterruptHandler<embassy_stm32::peripherals::BDMA_CH1>;
});
embassy_stm32::bind_interrupts!(struct Ch394IntIrqs {
    // DRDY's handler first, by line 10's pending bit; then the CH394 INT#'s own handler, line 13
    // only. Embassy's EXTI handler, which masked every line it found pending (line 10 among
    // them), is not bound (keyed 48's M1): nothing on this vector masks line 10.
    // ExtiEnter and ExtiLeave around them: the vector's entries and time for the load line
    // (wakes.rs; openg7250's P0), the cycle counter read only.
    EXTI15_10 => crate::wakes::ExtiEnter, crate::rx::DrdyHandler, Ch394IntHandler, crate::wakes::ExtiLeave;
});

/// The net task's wait on the CH394 INT# (PC13, active low): woken by [`Ch394IntHandler`].
static INT_WAKER: embassy_sync::waitqueue::AtomicWaker = embassy_sync::waitqueue::AtomicWaker::new();

/// Bound to EXTI15_10 after rx.rs DrdyHandler, in place of embassy's EXTI handler (keyed 48's
/// M1): reads EXTI PR1 once and, with line 13 pending, clears line 13's bit alone and wakes the
/// net task (fpga_gate::ch394_int_pending, host-tested). It masks no line: line 13 stays
/// unmasked from [`Ch394Int::new`] on, an INT# edge with no waiter only wakes nobody, and line
/// 10's IMR1 bit is written only by rx::start and rx::stop.
pub struct Ch394IntHandler;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for Ch394IntHandler {
    unsafe fn on_interrupt() {
        if g7250_safety::fpga_gate::ch394_int_pending(embassy_stm32::pac::EXTI.pr(0).read().0) {
            embassy_stm32::pac::EXTI.pr(0).write(|w| w.0 = g7250_safety::fpga_gate::ch394_int_clear_word());
            INT_WAKER.wake();
        }
    }
}

/// The CH394 INT# on PC13 (pull-up, active low), its EXTI line 13 on the falling edge: in place
/// of embassy's ExtiInput (keyed 48's M1).
pub struct Ch394Int {
    pin: Input<'static>,
}

impl Ch394Int {
    /// PC13 as an input with its pull-up, and EXTI line 13 from port C on the falling edge,
    /// unmasked once here. EXTI15_10 is enabled in the NVIC by embassy's init (exti feature).
    fn new(pin: embassy_stm32::Peri<'static, embassy_stm32::peripherals::PC13>) -> Self {
        let pin = Input::new(pin, Pull::Up);
        const LINE: usize = g7250_safety::fpga_gate::CH394_INT_LINE as usize;
        cortex_m::interrupt::free(|_| {
            // SYSCFG EXTICR4 field 1: line 13 from port C (2).
            embassy_stm32::pac::SYSCFG.exticr(3).modify(|w| w.set_exti(1, 2));
            embassy_stm32::pac::EXTI.rtsr(0).modify(|w| w.set_line(LINE, false));
            embassy_stm32::pac::EXTI.ftsr(0).modify(|w| w.set_line(LINE, true));
            embassy_stm32::pac::EXTI.pr(0).write(|w| w.0 = g7250_safety::fpga_gate::ch394_int_clear_word());
            embassy_stm32::pac::EXTI.imr(0).modify(|w| w.set_line(LINE, true));
        });
        Ch394Int { pin }
    }

    /// Until INT# is low: at once if it is, else until the handler's wake finds it low. The waker
    /// is registered before the level is read, so an edge between the two still wakes the task.
    async fn wait_for_low(&mut self) {
        core::future::poll_fn(|cx| {
            INT_WAKER.register(cx.waker());
            if self.pin.is_low() { core::task::Poll::Ready(()) } else { core::task::Poll::Pending }
        })
        .await
    }
}

impl CsDevice<'_> {
    /// One full-duplex transfer of `data` in place by BDMA, through the SRAM4 buffer, waited for
    /// here (the CH394 driver is synchronous). The CPU does no per-byte work: a transfer costs its
    /// wire time (0054).
    fn dma_in_place(&mut self, data: &mut [u8]) -> Result<(), spi::Error> {
        for chunk in data.chunks_mut(DMA_BUF) {
            // SAFETY: SPI6_DMA is used only here, by the one CsDevice, one transfer at a time.
            let buf = unsafe { &mut (*core::ptr::addr_of_mut!(SPI6_DMA)).assume_init_mut()[..chunk.len()] };
            buf.copy_from_slice(chunk);
            self.dma_bounded(buf)?;
            // SAFETY: as above; the transfer has ended (or was stopped and its error returned).
            let buf = unsafe { &(*core::ptr::addr_of!(SPI6_DMA)).assume_init_ref()[..chunk.len()] };
            chunk.copy_from_slice(buf);
        }
        Ok(())
    }
}

/// Clear OVR (and the other error flags) of SPI6: SPI_IFCR, RM0468.
/// The most bytes a lean transaction carries ([`lean_in_place`]): the CH394's command header and
/// register data; DMA_MIN and over go by BDMA.
const LEAN_MAX: usize = 64;
/// Bytes written ahead of those read in a lean transaction: well inside SPI6's FIFO, so its
/// receive side never overruns.
const LEAN_AHEAD: usize = 4;

/// One SPI6 transfer of `buf` in place, the chip select already low (keyed 48's (A), openg7250's
/// go): the whole transaction as one transfer of known length (CR2.TSIZE), one CSTART, the FIFO
/// fed and drained by the byte with at most [`LEAN_AHEAD`] in flight, its end on SR.EOT; then
/// SPI6 off and TSIZE back to 0, as embassy's transfers expect it. embassy's blocking transfer
/// instead turned SPI6 off and on for each operation and waited out every byte's round trip
/// alone (CSTART, TXP, RXP per byte). Bounded: past g7250_radio::ddc::lean_poll_bound(len)
/// status reads, or on an overrun or mode fault, SPI6 is stopped the same way and an SPI error
/// returned (gate's O1 on 220: no unbounded wait on SPI6).
fn lean_in_place(buf: &mut [u8]) -> Result<(), spi::Error> {
    use embassy_stm32::pac::SPI6;
    let n = buf.len();
    if n == 0 {
        return Ok(());
    }
    SPI6.cr1().modify(|w| w.set_spe(false));
    SPI6.cr2().modify(|w| w.set_tsize(n as u16));
    SPI6.cr1().modify(|w| w.set_spe(true));
    SPI6.cr1().modify(|w| w.set_cstart(true));
    let tx = SPI6.txdr32().as_ptr() as *mut u8;
    let rx = SPI6.rxdr32().as_ptr() as *const u8;
    let (mut sent, mut got) = (0usize, 0usize);
    let mut polls = g7250_radio::ddc::lean_poll_bound(n);
    let ok = loop {
        let sr = SPI6.sr().read();
        if sr.ovr() || sr.modf() {
            break false;
        }
        if got == n && sr.eot() {
            break true;
        }
        if sent < n && sent - got < LEAN_AHEAD && sr.txp() {
            // SAFETY: an 8-bit write to SPI6's TXDR (DSIZE 8), one frame.
            unsafe { core::ptr::write_volatile(tx, buf[sent]) };
            sent += 1;
        }
        if got < n && sr.rxp() {
            // SAFETY: an 8-bit read of SPI6's RXDR, one frame.
            buf[got] = unsafe { core::ptr::read_volatile(rx) };
            got += 1;
        }
        polls -= 1;
        if polls == 0 {
            break false;
        }
    };
    SPI6.ifcr().write(|w| {
        w.set_eotc(true);
        w.set_txtfc(true);
    });
    SPI6.cr1().modify(|w| w.set_spe(false));
    SPI6.cr2().modify(|w| w.set_tsize(0));
    if ok {
        Ok(())
    } else {
        spi6_clear_errors();
        LEAN_STUCK.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        Err(spi::Error::Overrun)
    }
}

/// Lean transactions ended at their bound or by an SPI6 error ([`lean_in_place`]), counted with
/// the kept transfers' stops in the load line's spi_dma_stuck.
static LEAN_STUCK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Kept SPI6 transfers stopped at their bound since start ([`CsDevice::stop_kept`]; the load
/// line's spi_dma_stuck).
static SPI_DMA_STUCK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The 32-bit microsecond clock a kept transfer's bound is measured on.
fn now_us32() -> u32 {
    crate::now().as_micros() as u32
}

fn spi6_clear_errors() {
    embassy_stm32::pac::SPI6.ifcr().write(|w| {
        w.set_ovrc(true);
        w.set_udrc(true);
        w.set_modfc(true);
        w.set_eotc(true);
        w.set_txtfc(true);
    });
}

impl ErrorType for CsDevice<'_> {
    type Error = spi::Error;
}

impl g7250_ch394::DeferredWrite for CsDevice<'_> {
    /// The header by the CPU, then `data` through the SRAM4 buffer by BDMA, started and left
    /// going out: the 1444 bytes of a DDC0 packet take 722 us at 16 MHz, in which the net task
    /// packs the next packet instead of waiting (fw-m4's item (a), openg7250 12 Dec). Data that
    /// is short, or longer than the buffer, goes at once, as in `transaction`.
    fn start_write(&mut self, head: &[u8], data: &[u8]) -> Result<bool, spi::Error> {
        self.finish_write()?;
        // A short datagram (header and data within LEAN_MAX, the status packet) goes at once as one
        // lean transfer (S3); one that is short of BDMA's minimum or longer than its buffer too.
        // For a caller: such a datagram is not left going out; the core waits its bus time here,
        // as in `transaction` (gate 318 N1). Today only DDC0's 1444-byte packets come here.
        if head.len() + data.len() <= LEAN_MAX || data.len() < DMA_MIN || data.len() > DMA_BUF {
            return self.transaction(&mut [Operation::Write(head), Operation::Write(data)]).map(|()| false);
        }
        spi6_clear_errors();
        self.cs.set_low();
        let mut h = [0u8; 8];
        let h = &mut h[..head.len().min(8)];
        h.copy_from_slice(&head[..h.len()]);
        if let Err(e) = lean_in_place(h) {
            self.cs.set_high();
            spi6_clear_errors();
            return Err(e);
        }
        spi_bytes(h.len() + data.len());
        // SAFETY: SPI6_DMA is used only by this CsDevice, one transfer at a time: the one before
        // has ended (finish_write above).
        let buf = unsafe { &mut (*core::ptr::addr_of_mut!(SPI6_DMA)).assume_init_mut()[..data.len()] };
        buf.copy_from_slice(data);
        self.kept_at = now_us32();
        self.kept_len = data.len();
        let kept = keep(self.bus.transfer_in_place(buf));
        self.deferred = Some(kept);
        // The first poll starts the transfer; it may also end it.
        if let Some(r) = self.poll_deferred_once() {
            return self.close(r).map(|()| false);
        }
        Ok(true)
    }

    fn finish_write(&mut self) -> Result<(), spi::Error> {
        if self.deferred.is_none() {
            return Ok(());
        }
        // A kept read ended here, by the transaction that comes next: its bytes are lost.
        if let Some(Reading::Coming(_)) = self.reading {
            self.reading = Some(Reading::Lost);
        }
        self.wait_kept()
    }
}

impl g7250_ch394::DeferredRead for CsDevice<'_> {
    /// The header by the CPU, then `len` bytes by BDMA into SPI6_DMA (zeros sent), started and
    /// left coming in: the 1444 bytes of a DUC I&Q datagram take 722 us at 16 MHz, in which the
    /// net task handles the datagram before it (fw-m4's item 3; gate review 172). Short reads, or
    /// longer than the buffer, are left to finish_read, which reads them at once. The transfer is
    /// the one `dma_in_place` makes, in the same transaction: only the time it is waited for moves.
    fn start_read(&mut self, head: &[u8], len: usize) -> Result<bool, spi::Error> {
        g7250_ch394::DeferredWrite::finish_write(self)?;
        if !(DMA_MIN..=DMA_BUF).contains(&len) {
            return Ok(false);
        }
        spi6_clear_errors();
        self.cs.set_low();
        let mut h = [0u8; 8];
        let h = &mut h[..head.len().min(8)];
        h.copy_from_slice(&head[..h.len()]);
        if let Err(e) = lean_in_place(h) {
            self.cs.set_high();
            spi6_clear_errors();
            return Err(e);
        }
        spi_bytes(h.len() + len);
        // SAFETY: SPI6_DMA is used only by this CsDevice, one transfer at a time: the one before
        // has ended (finish_write above), and none starts before finish_read or abort_read (the
        // driver's RecvPending holds the Ch394, so no access to the chip comes between).
        let buf = unsafe { &mut (*core::ptr::addr_of_mut!(SPI6_DMA)).assume_init_mut()[..len] };
        buf.fill(0);
        self.kept_at = now_us32();
        self.kept_len = len;
        let kept = keep(self.bus.transfer_in_place(buf));
        self.deferred = Some(kept);
        self.reading = Some(Reading::Coming(len));
        // The first poll starts the transfer; it may also end it.
        if let Some(r) = self.poll_deferred_once() {
            let r = self.close(r);
            self.reading = Some(Reading::Ended(len, r));
        }
        Ok(true)
    }

    fn finish_read(&mut self, head: &[u8], out: &mut [u8]) -> Result<(), spi::Error> {
        let len = match self.reading.take() {
            None => return self.transaction(&mut [Operation::Write(head), Operation::Read(out)]),
            Some(Reading::Lost) => return Err(spi::Error::Overrun),
            Some(Reading::Ended(len, r)) => {
                r?;
                len
            }
            Some(Reading::Coming(len)) => {
                self.wait_kept()?;
                len
            }
        };
        // SAFETY: as in start_read; the transfer has ended, the bytes are the read's.
        let buf = unsafe { &(*core::ptr::addr_of!(SPI6_DMA)).assume_init_ref()[..len] };
        let n = len.min(out.len());
        out[..n].copy_from_slice(&buf[..n]);
        Ok(())
    }

    fn abort_read(&mut self) -> Result<(), spi::Error> {
        if let Some(Reading::Coming(_)) = self.reading.take() {
            return self.wait_kept();
        }
        Ok(())
    }
}

/// Put `fut` in [`DEFERRED`]; how to poll and drop it.
fn keep<F: core::future::Future<Output = Result<(), spi::Error>>>(fut: F) -> Deferred {
    const { assert!(core::mem::size_of::<F>() <= DEFERRED_BYTES && core::mem::align_of::<F>() <= 8) };
    let p = core::ptr::addr_of_mut!(DEFERRED) as *mut u8;
    // SAFETY: the slot is free (no transfer is kept: finish_write ran before), large and aligned
    // enough (checked above). The future borrows the bus and SPI6_DMA; neither is touched again
    // until it is dropped (every transaction and start_write finishes it first), so the borrow
    // it was made with stays in effect in fact while the slot holds it.
    unsafe { core::ptr::write(p as *mut F, fut) };
    Deferred { poll: poll_deferred::<F>, drop: drop_deferred::<F> }
}

impl CsDevice<'_> {
    /// The kept transfer to its end, closed as `close` closes it; or, past its bound
    /// (g7250_radio::ddc::dma_overdue: four wire times plus 500 us), stopped
    /// ([`CsDevice::stop_kept`]) and reported as an SPI error. The only wait on a kept transfer
    /// (crates/layout/tests/forbidden.rs): a DMA request or end that never comes costs that
    /// transfer, not the net task, the tasks beside it on the thread-mode executor and the
    /// watchdog (emu's b609d on 943d0290: the image stopped at radio 17.27 s streaming DDC0, the
    /// IWDG reset it at 19.153 s; openg7250's go).
    fn wait_kept(&mut self) -> Result<(), spi::Error> {
        match self.poll_bounded() {
            Some(r) => self.close(r),
            None => self.stop_kept(),
        }
    }

    /// The kept transfer polled until it ends (its result) or overruns its bound (None, the
    /// caller stops it with [`CsDevice::stop_kept`]). The only loop on a kept transfer. Past the
    /// bound it is polled once more (as g7250_radio::telemetry::bounded_wait): an interrupt
    /// between a poll and the time check that outlasted the bound does not stop a transfer that
    /// ended meanwhile.
    fn poll_bounded(&mut self) -> Option<Result<(), spi::Error>> {
        loop {
            if let Some(r) = self.poll_deferred_once() {
                return Some(r);
            }
            if g7250_radio::ddc::dma_overdue(self.kept_at, now_us32(), self.kept_len) {
                return self.poll_deferred_once();
            }
        }
    }

    /// One BDMA transfer of `buf` (in SPI6_DMA) in place, inside a transaction (the chip select
    /// stays low), waited with the kept transfers' bound (keyed 48's (A), openg7250's go: these
    /// were embassy_futures::block_on, unbounded, which f0d1c1f5 left; emu's b609r hangs). Past the
    /// bound the transfer is stopped and counted as a kept one is, and an SPI error returned.
    fn dma_bounded(&mut self, buf: &'static mut [u8]) -> Result<(), spi::Error> {
        self.kept_at = now_us32();
        self.kept_len = buf.len();
        let kept = keep(self.bus.transfer_in_place(buf));
        self.deferred = Some(kept);
        match self.poll_bounded() {
            Some(r) => r,
            None => self.stop_kept(),
        }
    }

    /// A kept transfer past its bound: its future dropped, which stops its BDMA channels
    /// (embassy's Transfer::drop clears EN); SPI6 off with its DMA requests off, so the next
    /// transaction starts it afresh; the chip select high, the error flags cleared; counted
    /// (spi_dma_stuck on the load line). The caller gets an SPI error, which every caller already
    /// takes as a failed transfer.
    fn stop_kept(&mut self) -> Result<(), spi::Error> {
        if let Some(d) = self.deferred.take() {
            let p = core::ptr::addr_of_mut!(DEFERRED) as *mut u8;
            // SAFETY: `d` is for the live future in the slot; it is dropped once, here, and the
            // slot is not used again until the next `keep`.
            unsafe { (d.drop)(p) };
        }
        embassy_stm32::pac::SPI6.cr1().modify(|w| w.set_spe(false));
        embassy_stm32::pac::SPI6.cfg1().modify(|w| {
            w.set_txdmaen(false);
            w.set_rxdmaen(false);
        });
        self.cs.set_high();
        spi6_clear_errors();
        SPI_DMA_STUCK.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        Err(spi::Error::Overrun)
    }

    /// One poll of the kept transfer: its result once it has ended (dropped then), else None.
    fn poll_deferred_once(&mut self) -> Option<Result<(), spi::Error>> {
        let d = self.deferred.as_ref()?;
        let p = core::ptr::addr_of_mut!(DEFERRED) as *mut u8;
        // SAFETY: `deferred` is Some only while the slot holds the live future these are for.
        match unsafe { (d.poll)(p) } {
            core::task::Poll::Pending => None,
            core::task::Poll::Ready(r) => {
                // SAFETY: as above; the slot is not used again until the next `keep`.
                unsafe { (d.drop)(p) };
                self.deferred = None;
                Some(r)
            }
        }
    }

    /// The end of a kept write's transaction, as `transaction` ends one: the bus flushed, the
    /// chip select high, the error flags cleared after a failure.
    fn close(&mut self, r: Result<(), spi::Error>) -> Result<(), spi::Error> {
        let f = SpiBus::<u8>::flush(&mut self.bus);
        self.cs.set_high();
        if r.is_err() || f.is_err() {
            spi6_clear_errors();
        }
        r.and(f)
    }
}

/// `n` bytes over SPI6 in this second (the load line's spi_bytes_ps; keyed 48's P4-b).
fn spi_bytes(n: usize) {
    crate::wakes::count(crate::wakes::Net::SpiBytes, n as u64);
}

impl SpiDevice for CsDevice<'_> {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), spi::Error> {
        // A write left going out ends first (the CH394 driver already does this).
        g7250_ch394::DeferredWrite::finish_write(self)?;
        spi_bytes(ops.iter().map(|op| match op {
            Operation::Read(b) => b.len(),
            Operation::Write(b) => b.len(),
            Operation::Transfer(rd, wr) => rd.len().max(wr.len()),
            Operation::TransferInPlace(b) => b.len(),
            Operation::DelayNs(_) => 0,
        }).sum());
        spi6_clear_errors();
        self.cs.set_low();
        // Keyed 48's (A): a transaction of LEAN_MAX bytes at most in all (the command header and
        // register data, or a short datagram such as the 60-byte status packet) goes as one lean
        // transfer, whatever its operations' lengths: the same bus time without BDMA's set-up and
        // the copies through SRAM4 (0152 (a) cut S3: the status packet's 3 + 60 bytes went by
        // BDMA, about 5 us of CPU a packet, 1000 packets a keyed second).
        let lean_len: usize = ops.iter().map(|op| match op {
            Operation::Read(b) => b.len(),
            Operation::TransferInPlace(b) => b.len(),
            Operation::Write(b) => b.len(),
            _ => LEAN_MAX + 1,
        }).fold(0, |a, l| a.saturating_add(l));
        if lean_len <= LEAN_MAX {
            let mut buf = [0u8; LEAN_MAX];
            let mut at = 0;
            for op in ops.iter() {
                let l = match op {
                    Operation::Write(b) => {
                        buf[at..at + b.len()].copy_from_slice(b);
                        b.len()
                    }
                    Operation::TransferInPlace(b) => {
                        buf[at..at + b.len()].copy_from_slice(b);
                        b.len()
                    }
                    Operation::Read(b) => b.len(),
                    _ => 0,
                };
                at += l;
            }
            let r = lean_in_place(&mut buf[..lean_len]);
            self.cs.set_high();
            let mut at = 0;
            for op in ops.iter_mut() {
                match op {
                    Operation::Read(b) => {
                        let l = b.len();
                        b.copy_from_slice(&buf[at..at + l]);
                        at += l;
                    }
                    Operation::TransferInPlace(b) => {
                        let l = b.len();
                        b.copy_from_slice(&buf[at..at + l]);
                        at += l;
                    }
                    Operation::Write(b) => at += b.len(),
                    _ => {}
                }
            }
            return r;
        }
        let mut r = Ok(());
        for op in ops.iter_mut() {
            r = match op {
                Operation::Read(b) => {
                    b.fill(0);
                    if b.len() >= DMA_MIN { self.dma_in_place(b) } else { lean_in_place(b) }
                }
                Operation::Write(b) if b.len() >= DMA_MIN => {
                    let mut res = Ok(());
                    for chunk in b.chunks(DMA_BUF) {
                        // SAFETY: as in dma_in_place.
                        let buf = unsafe { &mut (*core::ptr::addr_of_mut!(SPI6_DMA)).assume_init_mut()[..chunk.len()] };
                        buf.copy_from_slice(chunk);
                        res = self.dma_bounded(buf);
                        if res.is_err() {
                            break;
                        }
                    }
                    res
                }
                Operation::Write(b) => {
                    let mut tmp = [0u8; 64];
                    let mut res = Ok(());
                    for chunk in b.chunks(tmp.len()) {
                        let t = &mut tmp[..chunk.len()];
                        t.copy_from_slice(chunk);
                        res = lean_in_place(t);
                        if res.is_err() {
                            break;
                        }
                    }
                    res
                }
                // Gate's N1 on 227: no embassy per-byte transfer on SPI6. The CH394 driver builds no
                // Operation::Transfer; a short one goes lean, a longer one is refused as an error.
                Operation::Transfer(rd, wr) => {
                    let n = rd.len().max(wr.len());
                    if n > LEAN_MAX {
                        Err(spi::Error::Overrun)
                    } else {
                        let mut t = [0u8; LEAN_MAX];
                        t[..wr.len()].copy_from_slice(wr);
                        let r = lean_in_place(&mut t[..n]);
                        let l = rd.len();
                        rd.copy_from_slice(&t[..l]);
                        r
                    }
                }
                Operation::TransferInPlace(b) => lean_in_place(b),
                Operation::DelayNs(_) => Ok(()),
            };
            if r.is_err() {
                break;
            }
        }
        let f = SpiBus::<u8>::flush(&mut self.bus);
        self.cs.set_high();
        if r.is_err() || f.is_err() {
            spi6_clear_errors();
        }
        r.and(f)
    }
}

pub struct NetPins<'d> {
    pub spi: embassy_stm32::Peri<'d, embassy_stm32::peripherals::SPI6>,
    pub sck: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PG13>,
    pub mosi: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PG14>,
    pub miso: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PG12>,
    pub cs: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PG15>,
    pub rst: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PB5>,
    /// BDMA channels for SPI6 (D3; the only DMA that reaches SPI6, RM0468).
    pub rx_dma: embassy_stm32::Peri<'d, embassy_stm32::peripherals::BDMA_CH0>,
    /// CH394 INT# ([HIS] HIS 40: PC13, active low, VERIFIED; no board pull-up known, F2-Q4:
    /// the MCU's pull-up).
    pub int: embassy_stm32::Peri<'d, embassy_stm32::peripherals::PC13>,
    pub int_exti: embassy_stm32::Peri<'d, embassy_stm32::peripherals::EXTI13>,
    pub tx_dma: embassy_stm32::Peri<'d, embassy_stm32::peripherals::BDMA_CH1>,
}

type Chip = Ch394<CsDevice<'static>>;

pub fn ip_str(ip: Ip) -> heapless::String<16> {
    use core::fmt::Write;
    let mut s = heapless::String::new();
    let _ = write!(s, "{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]);
    s
}

/// A MAC address for the link. HIS 40: the CH394 provides one in its own register set; whether
/// it is unique per unit is not verified (HIS-15). If the chip holds none (all zero, all ones or
/// a group address), derive a locally administered one from the MCU's 96-bit unique ID (RM0468, "Unique
/// device ID register", 0x1FF1E800) and write it to the chip.
/// Returns the address in use and, for a derived one, the CH394 value rejected.
/// The MAC address in use, and the CH394's own when it was rejected and one derived instead.
type MacInUse = ([u8; 6], Option<[u8; 6]>);

fn mac_or_derived(chip: &mut Chip) -> Result<MacInUse, ChError<spi::Error>> {
    let m = chip.mac()?;
    if netcfg::usable_mac(m) {
        return Ok((m, None));
    }
    // SAFETY: the unique ID is a read-only system memory area, always mapped.
    let uid: [u32; 3] = unsafe { core::ptr::read_volatile(0x1FF1_E800 as *const [u32; 3]) };
    let d = netcfg::mac_from_uid(uid);
    chip.write(g7250_ch394::bsb::COMMON, g7250_ch394::common::SHAR, &d)?;
    Ok((d, Some(m)))
}

async fn bring_up(pins: NetPins<'static>) -> Result<(Chip, Ch394Int), ChError<spi::Error>> {
    // RST# has been low since the safe state at start (HIS 85: held until the product brings it
    // up). Keep it low a while longer, then release. [HIS] HIS 40 (`d199d33`): the chip must not
    // be accessed 12-19 ms after RST# goes high (VERIFIED, CH394DS1 10.4.3); the minimum low
    // time is still open. 10 ms low (after the time since start) and 200 ms before the first
    // access are well outside both.
    let mut rst = Output::new(pins.rst, Level::Low, Speed::Low);
    crate::after_ms(10).await;
    rst.set_high();
    core::mem::forget(rst); // keep the pin driven high for the rest of the run
    crate::after_ms(200).await;

    let mut cfg = spi::Config::default();
    cfg.frequency = Hertz(SPI_HZ);
    cfg.mode = spi::MODE_0;
    let bus = Spi::new(pins.spi, pins.sck, pins.mosi, pins.miso, pins.tx_dma, pins.rx_dma, Spi6DmaIrqs, cfg);
    let cs = Output::new(pins.cs, Level::High, Speed::VeryHigh);
    let mut chip = Ch394::new(CsDevice { bus, cs, deferred: None, reading: None, kept_at: 0, kept_len: 0 });
    // A stuck access stalls the loop about one tick gap, not the driver's default of about 1 s
    // (g7250_radio::ddc::CHIP_POLL_LIMIT; emu's R1 on ba4165fa, openg7250 13 Dec).
    chip.poll_limit = g7250_radio::ddc::CHIP_POLL_LIMIT;
    let mut last = Err(ChError::NoChip(0));
    for _ in 0..10 {
        last = chip.probe();
        if last.is_ok() {
            break;
        }
        crate::after_ms(100).await;
    }
    let v = last?;
    println!("net: CH394 answers, version register {:#04x}", v);
    // The socket buffers ([BUF_RX_KIB], [BUF_TX_KIB]); the CH394 has no flow control in UDP mode,
    // so a packet that does not fit is lost (T-B10-L13).
    chip.set_buffers(BUF_RX_KIB, BUF_TX_KIB)?;
    // INT# on received datagrams of every socket (each socket's Sn_INTE is set to RECV only when
    // it opens): the net loop sleeps until a datagram arrives, at most 2 ms (0054; T-B5-20).
    chip.enable_recv_interrupts(0xFF)?;
    // EXTI13, taken so nothing else claims line 13 (Ch394Int sets the line up itself; M1).
    let _ = pins.int_exti;
    let int = Ch394Int::new(pins.int);
    Ok((chip, int))
}

async fn wait_link(chip: &mut Chip) -> g7250_ch394::Link {
    let start = crate::now();
    loop {
        match chip.link() {
            Ok(l) if l.up => return l,
            Ok(l) if crate::since(start) > Duration::from_secs(5) => return l,
            _ => crate::after_ms(100).await,
        }
    }
}

/// DHCP at power-on (A1.11): DISCOVER, OFFER, REQUEST, ACK on socket 7 port 68.
async fn dhcp(chip: &mut Chip, mac: [u8; 6], xid: u32) -> Option<(NetConfig, g7250_proto::dhcp::Timers, Ip)> {
    chip.set_ip([0; 4], [0; 4], [0; 4]).ok()?;
    chip.udp_open(SOCK_MGMT, dhcp::CLIENT_PORT).ok()?;
    let mut msg = [0u8; dhcp::MSG_LEN];
    let mut rx = [0u8; 600];
    let result = 'outer: {
        for attempt in 0..3u32 {
            let x = xid.wrapping_add(attempt);
            let n = dhcp::discover(x, mac, &mut msg);
            if chip.udp_send(SOCK_MGMT, [255; 4], dhcp::SERVER_PORT, &msg[..n]).is_err() {
                continue;
            }
            let Some(offer) = wait_reply(chip, &mut rx, x, mac, dhcp::OFFER).await else { continue };
            let n = dhcp::request(x, mac, offer.yiaddr, offer.server, &mut msg);
            if chip.udp_send(SOCK_MGMT, [255; 4], dhcp::SERVER_PORT, &msg[..n]).is_err() {
                continue;
            }
            match wait_reply(chip, &mut rx, x, mac, dhcp::ACK).await {
                Some(ack) => {
                    let mask = ack.mask.or(offer.mask).unwrap_or([255, 255, 255, 0]);
                    let gw = ack.router.or(offer.router).unwrap_or([0; 4]);
                    if netcfg::valid_host(ack.yiaddr, mask) {
                        let server = if ack.server == [0; 4] { offer.server } else { ack.server };
                        break 'outer Some((NetConfig { mode: Mode::Dhcp, ip: ack.yiaddr, mask, gateway: gw }, ack.timers(), server));
                    }
                }
                None => continue,
            }
        }
        None
    };
    let _ = close_sent(chip, SOCK_MGMT).await;
    result
}

async fn wait_reply(chip: &mut Chip, rx: &mut [u8], xid: u32, mac: [u8; 6], want: u8) -> Option<dhcp::Reply> {
    let start = crate::now();
    while crate::since(start) < Duration::from_millis(g7250_radio::dhcp_client::WAIT_MS) {
        if let Ok(Some(d)) = chip.udp_recv(SOCK_MGMT, rx) {
            if let Some(r) = dhcp::parse(&rx[..d.len], xid, mac) {
                if r.msg_type == want {
                    return Some(r);
                }
                if r.msg_type == dhcp::NAK {
                    return None;
                }
            }
        } else {
            crate::after_ms(5).await;
        }
    }
    None
}

/// Bring up the address: static, or DHCP with link-local fall-back. In DHCP mode the returned
/// client goes on in the main loop: renewal, rebinding, and retries while link-local (A1.11).
/// Claim a link-local address as RFC 3927 section 2 (A1.11; 0049): the chip's own address at
/// 0.0.0.0 (it then answers no ARP for the candidate), socket 0 in MACRAW (the only socket that
/// can, [CH394] 7.2.1), probes and announcements from [`ipv4ll::Claim`], every conflict logged.
/// The caller has closed the other sockets. Ends with the address set and socket 0 closed.
async fn claim_link_local(chip: &mut Chip, claim: &mut ipv4ll::Claim) -> NetConfig {
    let _ = chip.set_ip([0; 4], [0; 4], [0; 4]);
    // Socket 0 in MACRAW, tried three times. If it cannot open, no probe can be sent: the
    // candidate is used unprobed, so that the radio stays reachable, and this is said as such on
    // the console and in the log (UNPROBED_CLAIMS); IP_CONFLI still guards the address in use.
    let mut open = Err(g7250_ch394::Error::Stuck);
    for _ in 0..3 {
        open = chip.macraw_open();
        if open.is_ok() {
            break;
        }
        crate::after_ms(10).await;
    }
    if let Err(e) = open {
        let c = claim.candidate();
        let _ = close_sent(chip, 0).await;
        let _ = chip.set_ip(c.ip, c.mask, c.gateway);
        unprobed(c.ip);
        println!("net: link-local {} used without probe or announcement: socket 0 cannot open in MACRAW ({:?})", ip_str(c.ip).as_str(), e);
        return c;
    }
    println!("net: probing link-local {} (RFC 3927)", ip_str(claim.candidate().ip).as_str());
    let mut f = [0u8; 1514];
    // Every probe and announcement must have left the chip for "probed and announced".
    let mut send_failed = 0u32;
    loop {
        let now = crate::now_ms();
        while let Ok(Some(n)) = chip.macraw_recv(&mut f) {
            let (before, cand) = (claim.conflicts(), claim.candidate().ip);
            claim.on_frame(&f[..n], now);
            if claim.conflicts() != before {
                println!(
                    "net: link-local address conflict on {} while probing; next candidate {}",
                    ip_str(cand).as_str(),
                    ip_str(claim.candidate().ip).as_str()
                );
            }
        }
        match claim.poll(now) {
            ipv4ll::Action::Send(frame) => {
                if let Err(e) = chip.macraw_send(&frame) {
                    send_failed += 1;
                    println!("net: FAULT link-local probe or announcement not sent ({:?})", e);
                }
            }
            ipv4ll::Action::Claimed(c) => {
                // The last announcement has left first (HIS 40 `8de5214c`).
                let _ = close_sent(chip, 0).await;
                let _ = chip.set_ip(c.ip, c.mask, c.gateway);
                if send_failed == 0 {
                    LL_UNPROBED_NOW.store(false, core::sync::atomic::Ordering::Relaxed);
                    println!("net: link-local {} probed and announced", ip_str(c.ip).as_str());
                } else {
                    unprobed(c.ip);
                    println!("net: link-local {} used, but {} of its probes and announcements were not sent", ip_str(c.ip).as_str(), send_failed);
                }
                return c;
            }
            ipv4ll::Action::None => {}
        }
        crate::after_ms(2).await;
    }
}

/// Link-local addresses taken without a complete probe and announcement (socket 0 not in MACRAW,
/// or a frame not sent): `GET_STATS` `ll_unprobed`, and logged by the net loop once the
/// management log exists (A1.11; 0057).
static UNPROBED_CLAIMS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// The link-local address in use is unprobed (`IDENTIFY` tag 24).
static LL_UNPROBED_NOW: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// A software reset of the CH394 was made ([`reset_chip`]): the net loop takes the link as down
/// until PHY_CFG bit 0 shows it up ([HIS] HIS 40, `1cc7d87e`).
static CHIP_RESET: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// An unprobed link-local claim (0057): counted, flagged for IDENTIFY, and the console line of
/// A1.11 once per claim (not an A3.5 fault; IP_CONFLI still guards the address).
fn unprobed(ip: Ip) {
    UNPROBED_CLAIMS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    LL_UNPROBED_NOW.store(true, core::sync::atomic::Ordering::Relaxed);
    println!("G7250 FAULT LINKLOCAL {} UNPROBED", ip_str(ip).as_str());
}

/// Every socket closed: before a probe on socket 0 and a new configuration (0049: discovery and
/// the other sockets are closed during the probe). Each once its last SEND has ended
/// ([`close_sent`]); a chip that does not end one is reset, which closes them all.
async fn close_all(chip: &mut Chip) {
    for s in 0..g7250_ch394::SOCKETS {
        if close_sent(chip, s).await {
            return;
        }
    }
}

/// Close socket `n` once its last SEND has ended ([HIS] HIS 40, `8de5214c`: no CLOSE or re-open
/// before INT_SEND_SUC or INT_TIMEOUT). With neither within
/// [`g7250_radio::dhcp_client::SEND_END_MS`] the chip is not responding: [`reset_chip`] instead
/// of a CLOSE. Returns true if the chip was reset (every socket is closed then).
async fn close_sent(chip: &mut Chip, n: u8) -> bool {
    let start = crate::now();
    loop {
        match chip.udp_close(n) {
            Err(ChError::SendUnderWay) if crate::since(start).as_millis() >= g7250_radio::dhcp_client::SEND_END_MS => {
                reset_chip(chip).await;
                return true;
            }
            Err(ChError::SendUnderWay) => crate::after_ms(1).await,
            _ => return false,
        }
    }
}

/// [HIS] HIS 40 (`8de5214c`): a chip that ends no SEND within the firmware's bound is not
/// responding; it is reset by MODE bit 7 (the software reset) instead of a CLOSE, and the
/// datagram is counted lost (`Ch394::lost`). Then set up as it was: socket buffers, INT#
/// sources, the MAC address if the firmware had set it, address, netmask and gateway; every
/// socket closed (the caller opens them). HIS 40 (`1cc7d87e`): the chip may be accessed 12-19 ms
/// after the reset command (MODE bit 7 clears itself); the 200 ms of the power-on bring-up are
/// waited, then the version register as there. Whether the reset drops the Ethernet link is not
/// known, so the link counts as down until PHY_CFG bit 0 shows it up ([`CHIP_RESET`], the net
/// loop's link check).
async fn reset_chip(chip: &mut Chip) {
    let mac = chip.mac().ok();
    let ip = chip.ip_config().ok();
    let lost = match chip.soft_reset() {
        Ok(n) => n,
        Err(e) => {
            // Nothing was reset or counted (fw-m2's nit on fb569f9d): said as such. The sockets'
            // re-open then fails and says so too.
            println!("net: FAULT CH394 not responding, and its software reset could not be written ({:?})", e);
            return;
        }
    };
    CHIP_RESET.store(true, core::sync::atomic::Ordering::Relaxed);
    println!(
        "net: FAULT CH394 not responding (a SEND ended neither by SEND_OK nor by TIMEOUT within {} ms): software reset, {} datagram(s) lost",
        g7250_radio::dhcp_client::SEND_END_MS,
        lost
    );
    crate::after_ms(200).await;
    for _ in 0..10 {
        if chip.probe().is_ok() {
            break;
        }
        crate::after_ms(100).await;
    }
    let _ = chip.set_buffers(BUF_RX_KIB, BUF_TX_KIB);
    let _ = chip.enable_recv_interrupts(0xFF);
    if let Some(m) = mac
        && chip.mac().ok() != Some(m) {
            let _ = chip.write(g7250_ch394::bsb::COMMON, g7250_ch394::common::SHAR, &m);
        }
    if let Some((ip, mask, gw)) = ip {
        let _ = chip.set_ip(ip, mask, gw);
    }
}

/// [HIS] HIS 40 (`1cc7d87e`): after a software reset the link counts as down until PHY_CFG bit 0
/// shows it up again (whether the reset drops it is not known): as a link loss, so a session ends
/// (B5.8), and the loop's link check brings it up. Called at the top of every net-loop pass,
/// right after [`recover_chip`] and before every `p2.tick`, so that after a reset from any path
/// (it takes 200 ms to 1.2 s, and the chip's waiting datagrams, a stop among them, are lost) the
/// session has ended before anything more goes to the owner: no status packet, push or DDC0
/// packet after the reset (fw-m4 on 0132). `crates/layout/tests/forbidden.rs` checks the order.
fn chip_reset_link_down(p2: &mut crate::p2::P2, last_link: &mut g7250_ch394::Link) {
    if CHIP_RESET.swap(false, core::sync::atomic::Ordering::Relaxed) {
        let down = g7250_ch394::Link { up: false, mbit_100: false, full_duplex: false };
        if *last_link != down {
            println!("net: link taken as down after the CH394 software reset, until PHY_CFG shows it up");
            *last_link = down;
            p2.set_link(down);
        }
    }
}

/// Before a CH394 reset in normal running (a SEND that never ends, HIS 40; gate on the net-task
/// sections, 30 Dec): armed or keyed, first the unkey to RF gone and the disarm (LINK_DOWN), with
/// the limits every ms meanwhile (rf_gone_wait, P2::rf_off_pass: drive 0, PB14), so the reset's
/// awaits never stand between a key and its limits; then the session ends (P2::end_for_chip_reset);
/// then the caller resets the chip ([`recover_chip`]).
async fn before_chip_reset(chip: &mut Chip, p2: &mut crate::p2::P2) {
    if p2.tx.state() != g7250_safety::tx::ArmState::Disarmed || p2.key.keyed_or_keying() {
        let since = crate::now_ms();
        p2.disarm_with(g7250_safety::tx::DropReason::LinkDown, chip, since);
        if !rf_gone_wait(chip, p2, since).await {
            println!("net: CH394 reset with RF not gone after t_reset_wait");
        }
    }
    p2.end_for_chip_reset(chip, crate::now_ms());
}

/// The net task ends (every return of [`run`]): with it the safety tick, the limits and the keyed
/// timeout stop, so the fault state with INTERNAL_ERROR `net-task-ended` (class 2: unkeyed,
/// disarmed, TX blocked until a reset; A3.5). forbidden.rs pins every return of run to it.
/// Out of line: eleven callers (the flash budget: 32 bytes at the stack's top).
#[inline(never)]
fn net_task_ends() {
    crate::fault::raise_internal(g7250_safety::fault::internal::NET_TASK);
}

/// After [`reset_chip`] in normal running: the P2 and management sockets open again, at the
/// address in use; socket 7 is no longer lent to DHCP.
async fn recover_chip(chip: &mut Chip, borrowed: &mut bool) -> bool {
    reset_chip(chip).await;
    *borrowed = false;
    if crate::p2::P2::open(chip).is_err() || chip.udp_open(SOCK_MGMT, m::PORT).is_err() {
        println!("net: FAULT cannot reopen the P2 and management ports after the CH394 reset");
        return false;
    }
    true
}

async fn configure(chip: &mut Chip, mac: [u8; 6], want: NetConfig, claim: &mut ipv4ll::Claim) -> (NetConfig, Source, Option<DhcpClient>) {
    if want.mode == Mode::Static && netcfg::valid_host(want.ip, want.mask) {
        let _ = chip.set_ip(want.ip, want.mask, want.gateway);
        return (want, Source::Static, None);
    }
    let xid = u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]) ^ crate::now().as_ticks() as u32;
    let found = dhcp(chip, mac, xid).await;
    // The client's timers start now, after the power-on exchange: started before it, the first
    // retry fell due at once and borrowed socket 7 just as the management port opened.
    let now = crate::now_ms();
    if let Some((c, lease, server)) = found {
        // Not probed yet: it is probed when the client falls back to it (A1.11; 0049).
        let ll = claim.candidate();
        let _ = chip.set_ip(c.ip, c.mask, c.gateway);
        // The lease as the server gives it, never lengthened (RFC 2131 section 4.4.5; T-A1-98).
        println!("net: DHCP lease {} ms from {}; renewal at {} ms", lease.end, ip_str(server).as_str(), lease.t1);
        return (c, Source::Dhcp, Some(DhcpClient::new(mac, xid.wrapping_add(16), ll, Some((c, server, lease)), now)));
    }
    // DHCP attempts first, then the probe and announcements, before any socket opens (0048, 0049).
    let _ = close_sent(chip, SOCK_MGMT).await;
    claim.restart(now);
    let ll = claim_link_local(chip, claim).await;
    println!("net: no DHCP lease; link-local, DHCP keeps trying (A1.11)");
    let now = crate::now_ms();
    (ll, Source::LinkLocal, Some(DhcpClient::new(mac, xid.wrapping_add(16), ll, None, now)))
}

/// One pass of the DHCP client after the power-on exchange (A1.11; 0041): retries while
/// link-local, renewal, rebinding. Socket 7 is borrowed (port 68) from a send until the client
/// stops listening, at most [`g7250_radio::dhcp_client::WAIT_MS`], and then always given back to
/// the management port, for a finished exchange as for an abandoned one.
/// Returns true when the client falls back to link-local (lease end, DHCPNAK): the caller then
/// probes it again with every socket closed ([`relink`]; 0049). Sets `stuck` when a SEND on
/// socket 7 has not ended within SEND_END_MS: the caller resets the chip ([`recover_chip`]).
/// [HIS] HIS 40 (`8de5214c`): socket 7 is neither closed for a borrow nor given back while its
/// last SEND (a management reply, or a DHCP message) is under way ([`TakeGate`]).
#[allow(clippy::too_many_arguments)]
fn dhcp_step(chip: &mut Chip, c: &mut DhcpClient, borrowed: &mut bool, gates: &mut [TakeGate; 2], stuck: &mut bool, cfg: &mut NetConfig, lease: &mut Option<NetConfig>, buf: &mut [u8], now: u64) -> bool {
    if !*borrowed {
        let under_way = matches!(chip.send_done(SOCK_MGMT), Ok(false));
        match gates[0].may_take(under_way, chip.sends[SOCK_MGMT as usize], now) {
            Take::Now => {}
            Take::Wait => return false,
            Take::ChipStuck => {
                *stuck = true;
                return false;
            }
        }
    }
    let mut relink = false;
    let mut actions: heapless::Vec<DhcpAction, 2> = heapless::Vec::new();
    if *borrowed
        && let Ok(Some(d)) = chip.udp_recv(SOCK_MGMT, buf) {
            let _ = actions.push(c.on_reply(&buf[..d.len], now));
        }
    let _ = actions.push(c.poll(now));
    for a in actions {
        match a {
            DhcpAction::None => {}
            DhcpAction::Send { to, msg } => {
                if !*borrowed {
                    // Its last SEND has ended (the gate above): the open's CLOSE goes ahead.
                    *borrowed = chip.udp_open(SOCK_MGMT, dhcp::CLIENT_PORT).is_ok();
                }
                // Not lent (the open failed): the message would leave from 7251, where no reply
                // can come (fw-m2's P1 on fb569f9d); the client retries at its next interval.
                if !*borrowed {
                    continue;
                }
                let mut b = [0u8; dhcp::MSG_LEN];
                let n = msg.encode(c.xid, c.mac(), &mut b);
                if chip.udp_send(SOCK_MGMT, to, dhcp::SERVER_PORT, &b[..n]).is_ok() {
                    // The give-back's bound counts from this SEND (fw-m2's B1 on fb569f9d).
                    gates[1].note_send(chip.sends[SOCK_MGMT as usize], now);
                }
            }
            DhcpAction::Use(new) if new == c.link_local() && new != *cfg => relink = true,
            DhcpAction::Use(new) => {
                if new.ip != cfg.ip || new.mask != cfg.mask {
                    // Another address: a C-1 change under A1.11a. The caller ends the session
                    // (SESSION_CHANGED while armed, nothing carried over) and takes the address
                    // only after RF is gone (address_change; T-A1-35); `cfg` stays the address in
                    // use until then.
                    *lease = Some(new);
                } else {
                    if new.gateway != cfg.gateway {
                        let _ = chip.set_ip(new.ip, new.mask, new.gateway);
                    }
                    *cfg = new;
                }
            }
        }
    }
    if *borrowed && !c.listening() {
        // udp_open closes first, and not while the last DHCP send is under way (an ARP for a
        // renewal's server): then socket 7 is given back on a later pass, at most SEND_END_MS
        // (HIS 40 `8de5214c` before A1.11's 2 s: no CLOSE before the SEND ends). A failed open
        // is tried again on the next pass.
        match chip.udp_open(SOCK_MGMT, m::PORT) {
            Ok(()) => {
                *borrowed = false;
                let _ = gates[1].may_take(false, 0, now);
            }
            Err(ChError::SendUnderWay) => {
                if gates[1].may_take(true, chip.sends[SOCK_MGMT as usize], now) == Take::ChipStuck {
                    *stuck = true;
                }
            }
            Err(_) => println!("net: FAULT cannot give socket 7 back to the management port; retrying"),
        }
    }
    relink
}

/// An address change (Table A3-1 event 9: Set IP, a management network change, a DHCP renewal
/// with another address, the lease's end, DHCPNAK, a conflict; A1.6 C-1, A1.11a): the session
/// ends (unkey, the arm dropped with SESSION_CHANGED), then the old address stays in use until RF
/// is gone, at most t_reset_wait from the unkey (A3.9a items 1, 1a). The key path's pass runs
/// every ms meanwhile (p2.rf_off_pass), which drives the unkey sequence, and sends nothing; the
/// session is over, so no P2 port needs reading.
/// Every caller changes the address only after this returns (T-A1-35, emu ek22 on 1aa884f7: the
/// new address 60 ms before RF was gone).
/// While armed, the drop goes to the owner first, from the old address, as for a SET_CONFIG C-1
/// change (A1.6: unkey and disarm, reply, RF gone, apply; A3.2: the `TX_ARM_STATE` push with the
/// reason): `TX_ARM_STATE`, `TX_ARM_TOKEN` and `TX_STATE` in one packet, one still within B9.4's
/// 1 ms of the last event packet 1 ms later. The session end clears the owner, so after it no
/// push could go (emu ek23 on b95e09d2: in T-A1-35 no drop push before the new address).
async fn address_change(chip: &mut Chip, p2: &mut crate::p2::P2) {
    let since = crate::now_ms();
    p2.disarm_with(g7250_safety::tx::DropReason::SessionChanged, chip, since);
    if p2.events_waiting() {
        crate::after_ms(1).await;
        p2.flush_before_reply(chip, crate::now_ms());
    }
    p2.address_changed(chip, since);
    if !rf_gone_wait(chip, p2, since).await {
        println!("net: address change after t_reset_wait with RF not gone");
    }
}

/// Passes past the bound of [`rf_gone_wait`] for the unkey run's own bound: it counts
/// `t_reset_wait` from its unkey, which comes at or after `since`, at most a pass later.
const BOUND_PASSES: u32 = 10;

/// The unkey at `since` run to RF gone (A3.9a item 1), at most `t_reset_wait` (item 1a): the key
/// path's pass every ms (p2.rf_off_pass), which drives the unkey sequence and sends nothing.
/// False if `t_reset_wait` ended it with RF not gone: then the fault state is entered first
/// (A3.9a item 1a, spec 17aa837f: `RF_NOT_KEYED`, which the unkey run raises at its own bound,
/// up to a pass after this one), pushed by sync_faults, before the caller's store write, reply or
/// address (fw-m2's F1 on dcdf63ab: the store write and the OK reply came before the fault).
async fn rf_gone_wait(chip: &mut Chip, p2: &mut crate::p2::P2, since: u64) -> bool {
    loop {
        let now = crate::now_ms();
        let gone = crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some());
        if g7250_radio::mgmt::address_change_proceeds(since, now, gone) {
            if gone {
                return true;
            }
            for _ in 0..BOUND_PASSES {
                p2.rf_off_pass(crate::now_ms());
                if crate::fault::now().active() || crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some()) {
                    break;
                }
                crate::after_ms(1).await;
            }
            p2.sync_faults(chip, crate::now_ms());
            return crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some());
        }
        crate::after_ms(1).await;
        p2.rf_off_pass(crate::now_ms());
    }
}

/// A link-local address chosen while running (lease end, DHCPNAK, a conflict): an address change
/// of A1.11a (the session ends), every socket closed, the probe on socket 0, at most about 10 s
/// (after 10 conflicts the claim waits 60 s first: no address, the sockets stay closed), then
/// the sockets open again (A1.11; 0049). False if they cannot be opened.
async fn relink(chip: &mut Chip, claim: &mut ipv4ll::Claim, p2: &mut crate::p2::P2, dhcpc: &mut Option<DhcpClient>, cfg: &mut NetConfig, borrowed: &mut bool) -> bool {
    address_change(chip, p2).await;
    close_all(chip).await;
    *borrowed = false;
    let c = claim_link_local(chip, claim).await;
    if let Some(d) = dhcpc.as_mut() {
        d.set_link_local(c);
    }
    *cfg = c;
    print_cfg(cfg, Source::LinkLocal);
    if crate::p2::P2::open(chip).is_err() || chip.udp_open(SOCK_MGMT, m::PORT).is_err() {
        println!("net: FAULT cannot reopen the P2 and management ports");
        return false;
    }
    true
}

/// DHCPDECLINE for a leased address in conflict (RFC 2131 section 3.1 item 5; 0049), broadcast
/// from port 68 on socket 7; the caller closes the sockets after it.
async fn send_decline(chip: &mut Chip, mac: [u8; 6], xid: u32, declined: Ip, server: Ip) {
    // Not before socket 7's last SEND has ended (HIS 40 `8de5214c`); a chip reset closes it.
    let _ = close_sent(chip, SOCK_MGMT).await;
    if chip.udp_open(SOCK_MGMT, dhcp::CLIENT_PORT).is_ok() {
        let mut b = [0u8; dhcp::MSG_LEN];
        let n = dhcp::decline(xid, mac, declined, server, &mut b);
        let _ = chip.udp_send(SOCK_MGMT, [255; 4], dhcp::SERVER_PORT, &b[..n]);
        crate::after_ms(20).await; // let it leave the CH394
    }
}

fn print_cfg(c: &NetConfig, s: Source) {
    println!(
        "net: address {} mask {} gateway {} ({:?})",
        ip_str(c.ip).as_str(),
        ip_str(c.mask).as_str(),
        ip_str(c.gateway).as_str(),
        s
    );
}

#[embassy_executor::task]
pub async fn run(pins: NetPins<'static>, id: Identity, mgmt: &'static mut crate::mgmt_init::MgmtInit, tx: g7250_safety::tx::TxCore, log: g7250_safety::logring::Ring<g7250_board::logmem::Mem>) {
    // RF_PATH_TEST's outputs (0125 (a); rf_path.rs), measurement builds only.
    #[cfg(feature = "measurement")]
    let mut rf_out = crate::rf_path::take();
    let (mut chip, mut int) = match bring_up(pins).await {
        Ok(c) => c,
        Err(e) => {
            println!("net: FAULT no answer from the CH394 ({:?}); network stays down", e);
            net_task_ends();
            return;
        }
    };
    let (mac, rejected) = match mac_or_derived(&mut chip) {
        Ok(m) => m,
        Err(e) => {
            println!("net: FAULT reading the MAC address ({:?})", e);
            net_task_ends();
            return;
        }
    };
    println!(
        "net: MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}{}",
        mac[0], mac[1], mac[2], mac[3], mac[4], mac[5],
        if rejected.is_some() { " (derived from the MCU unique ID: the CH394 held none)" } else { " (from the CH394)" }
    );
    let link = wait_link(&mut chip).await;
    println!("net: link {} Mbit/s {}", link.speed(), if link.full_duplex { "full duplex" } else { "half duplex" });

    // The RFC 3927 claim lives as long as the radio: its conflict count drives the rate limit.
    let mut claim = ipv4ll::Claim::new(mac, crate::now_ms());
    // The C-1 configuration in force (its mode is not that of `cfg`: a link-local fall-back holds
    // a link-local address under either mode), the one before the last change, and the stored
    // items before a SET_CONFIG change, for the fall-back of A1.6 C-4 (0049).
    // The start brings up the stored C-1 items (A1.6: the configuration survives a restart), the
    // factory configuration only when the store has none or they are not valid; logged below.
    let (start_cfg, start_note) = crate::mgmt_init::network_at_start(mgmt);
    println!("net: {}", start_note);
    let mut configured = start_cfg;
    let mut prev_cfg: Option<NetConfig> = None;
    let mut prev_stored: Option<heapless::Vec<u8, { m::payload::MAX_CONFIG }>> = None;
    // Set IP store writes, at most one per 60 s (B3.9; 0121).
    let mut set_ip_writes = netcfg::SetIpWrites::new();
    let (mut cfg, src, mut dhcpc) = configure(&mut chip, mac, start_cfg, &mut claim).await;
    // Socket 7 lent to DHCP (port 68) for a running exchange (A1.11).
    let mut dhcp_borrowed = false;
    // A borrow waits for a send under way on socket 7 (T-A1-50; dhcp_client::TakeGate).
    // [0] before a borrow, [1] before the give-back.
    let mut take_gates = [TakeGate::default(); 2];
    // HIS 40's bound on every socket's SEND, once a pass (fw-m2's B1 on f56be006).
    let mut send_watch = g7250_radio::dhcp_client::SendWatch::default();
    print_cfg(&cfg, src);

    // All P2 sockets of Table B2-1 (1024-1027, 1029, 1035, 7250); 1028 is never opened (0017).
    if let Err(e) = crate::p2::P2::open(&mut chip) {
        println!("net: FAULT cannot open the P2 ports ({:?})", e);
        net_task_ends();
        return;
    }
    println!("net: discovery listening on UDP 1024 (board G7250-P2, type {})", discovery::BOARD_TYPE);
    println!("net: P2 ports 1025 1026 1027 1029 1035 7250 open");
    let rec = g7250_radio::record::build(&g7250_radio::record::Params {
        fw_version: g7250_board::FW_VERSION,
        tx_implemented: g7250_safety::tx::TX_IMPLEMENTED,
        tx_calibrated: tx.calibrated(),
        rate_384: false, // P-NET-1: offered only once >= 50 MHz SPI is shown
        // DDC0: set by set_rx_cal below (the bus gate and P-RX-2 of the calibration set).
        rx_rates: None,
    });
    // The large state in statics, not in this task's future: the executor builds the future on
    // the stack at the spawn (once.rs; board/check-stack.py).
    static P2: crate::once::Once<crate::p2::P2> = crate::once::Once::new();
    static SERVER: crate::once::Once<Server<g7250_board::logmem::Mem>> = crate::once::Once::new();
    // Made in place: P2 is 5.5 KB (P2::init_at; board/check-stack.py).
    // SAFETY: init_at writes every field of P2.
    let p2 = unsafe { P2.init_in_place(|p| crate::p2::P2::init_at(p, tx, g7250_radio::regmap::RegMap::new(rec))) };
    p2.calibration_changed(mgmt.calibration.get(32..).unwrap_or(&[]));
    // IDENTIFY tag 20: record `tx` bit 4 (Table M-2; A1.12; T-A1-63).
    mgmt.identify.tx_calibrated = p2.tx.record_tx_bit4();
    p2.set_link(link);
    // TRIP_COUNT kept over a reset without power loss (A3.5; persist.rs).
    p2.key.trips = g7250_board::persist::trip_count();
    p2.regs.trip_count = p2.key.trips;
    // The transmit ranges of the configured region (A1.6 C-6).
    p2.key.set_region(crate::mgmt_init::region_from_config(&mgmt.config));
    // 0084 (a); under the measurement flag 50 MHz is not closed for its 0 W (0128).
    let flag = p2.key.measurement();
    p2.key.set_closed_bands(g7250_radio::mgmt::write::closed_bands(&mgmt.config, flag));
    // With the measurement flag's cap in force: a configuration write under the flag keeps it
    // (0105 item 4; key_band_limits).
    p2.key.set_band_limits(g7250_radio::mgmt::write::key_band_limits(&mgmt.config, flag));
    p2.regs.set_persistent_tx_time(g7250_radio::record::max_tx_time_ms(&mgmt.config)); // C-3 tag 7 (A3.4 rule 2)
    p2.regs.set_persistent_fwd_power(g7250_radio::record::band_limits_mw(&mgmt.config)); // C-3 tag 8 (A3.4 rule 2; 0118)
    // C-3 tags 9 and 10 over the build's S2 and T3 (T-A3-03; nothing without them).
    let (s2, t3) = g7250_radio::record::c3_s2_t3(&mgmt.config);
    p2.regs.set_persistent_s2_t3(s2, t3);
    // Management channel on socket 7 (A1.2, A1.3), after DHCP has given the socket back.
    if let Err(e) = chip.udp_open(SOCK_MGMT, m::PORT) {
        println!("net: FAULT cannot open the management port {} ({:?})", m::PORT, e);
        net_task_ends();
        return;
    }
    // Made in place: the server is 14 KB (Server::init_at; board/check-stack.py).
    // SAFETY: init_at writes every field of the server.
    let server = unsafe { SERVER.init_in_place(|p| Server::init_at(p, log)) };
    server.network_up(crate::now_ms());
    // A measurement build logs its kind and check 0.7's values once per start, for ctl's
    // preflight (provisional_rf::start_lines; FORBID text, never in a release).
    // The emulator keying build names itself once per start (0129 (a) item 2: "its start log
    // names it"), so a host and the log show which build runs.
    #[cfg(feature = "emu-keys")]
    {
        println!("app: TEST emu-keys build: simulated board values and pin facts; keys only with the emulator's identity");
        server.log.push(crate::now_ms(), format_args!("TEST emu-keys build: simulated board values and pin facts; keys only with the emulator's identity"));
        let set = mgmt.calibration.get(32..).unwrap_or(&[]);
        crate::emu_keys::tx_line(set, |a| println!("app: TEST {}", a));
        crate::emu_keys::tx_line(set, |a| server.log.push(crate::now_ms(), format_args!("TEST {}", a)));
        crate::emu_keys::identity_line(|a| println!("app: TEST {}", a));
        crate::emu_keys::identity_line(|a| server.log.push(crate::now_ms(), format_args!("TEST {}", a)));
    }
    // The threshold-mode keying build names itself too (0150 (a): its start-log marker), in the
    // keying build's "emu-keys build:" form, so the product image check refuses it by that text.
    #[cfg(feature = "emu-keys-prf3-mode0")]
    {
        println!("app: TEST emu-keys build: threshold mode (0150): P-RF-3 mode 0, P_rf_off 1000 mW, t_rf_off 30 ms; emulator only, never for a radio");
        server.log.push(crate::now_ms(), format_args!("TEST emu-keys build: threshold mode (0150): P-RF-3 mode 0, P_rf_off 1000 mW, t_rf_off 30 ms; emulator only, never for a radio"));
    }
    // The emulator keying and DDC0 build names itself too, before the two lines of its parts
    // (0142 Annex P: emulator-only, never for a radio; ddc0_keyed_max its value under test).
    #[cfg(feature = "emu-keys-ddc0")]
    {
        println!("app: TEST emu-keys-ddc0 build: emulator only, never for a radio; keys and runs DDC0, each guard in its own path; ddc0_keyed_max {} under test", g7250_radio::ddc::DDC0_KEYED_MAX_KSPS);
        server.log.push(crate::now_ms(), format_args!("TEST emu-keys-ddc0 build: emulator only, never for a radio; keys and runs DDC0, each guard in its own path; ddc0_keyed_max {} under test", g7250_radio::ddc::DDC0_KEYED_MAX_KSPS));
    }
    // The emulator DDC0 build likewise (0134 (a) item 3).
    #[cfg(feature = "emu-ddc0")]
    {
        println!("app: TEST emu-ddc0 build: emulator bus permit and simulated P-RX-2 (0134 H1 to H6: the rate index in byte 18 bits 7:6 and byte 23, P-RX-2's other bytes 0); the FPGA bus gate opens only with the emulator's identity");
        server.log.push(crate::now_ms(), format_args!("TEST emu-ddc0 build: emulator bus permit and simulated P-RX-2 (0134 H1 to H6: the rate index in byte 18 bits 7:6 and byte 23, P-RX-2's other bytes 0); the FPGA bus gate opens only with the emulator's identity"));
    }
    #[cfg(feature = "measurement")]
    for l in g7250_radio::provisional_rf::start_lines() {
        println!("app: {}", l.as_str());
        server.log.push(crate::now_ms(), format_args!("{}", l.as_str()));
    }
    mgmt.identify.mac = mac;
    // The first TX path check, from the boot stage's start (A3.6b; 0066 addendum: <= 100 ms).
    let first = crate::TX_CHECK_FIRST_US.load(core::sync::atomic::Ordering::Relaxed);
    server.stats.tx_check_first_us = first as u64;
    server.log.push(crate::now_ms(), format_args!("TX path check first at {} us after the boot stage start", first));
    // 0117 (a), T-B3-35: the fallback address, once per start, with the CH394 value rejected.
    if let Some(r) = rejected {
        server.log.push(
            crate::now_ms(),
            format_args!(
                "MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} from MCU unique ID; CH394 held {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], r[0], r[1], r[2], r[3], r[4], r[5]
            ),
        );
    }
    println!("net: TX path check first at {} us after the boot stage start", first);
    for n in &mgmt.store_notes {
        println!("net: {}", n);
        server.log.push(crate::now_ms(), format_args!("{n}"));
    }
    // The compactions of the start (a factory reset finished, a test build's), each with its
    // cause (0104 point 2).
    log_compactions(mgmt, server);
    server.log.push(crate::now_ms(), format_args!("{start_note}"));
    // 0120 (A1.12 item 2; T-A1-108): each stored calibration entry that today's checks refuse is
    // not held; named once per start. The stored set stays as it is.
    if let Ok(h) = g7250_proto::mgmt::payload::parse_set_calibration(mgmt.calibration.get(32..).unwrap_or(&[])) {
        let now = crate::now_ms();
        for id in g7250_radio::calset::failing_entries(h.entries) {
            let id = core::str::from_utf8(id).unwrap_or("?");
            server.log.push(now, format_args!("calibration: stored {id} fails today's checks; not held"));
        }
    }
    // Unreadable store words (double ECC error, 0065 point 5; T-A1-87): logged once per start,
    // with each item that then had no readable record. No fault, no reset.
    if mgmt.store_unreadable > 0 {
        let now = crate::now_ms();
        server.log.push(now, format_args!("store: {} unreadable flash words (ECC) skipped; the older records are used", mgmt.store_unreadable));
        let (cfg_f, cal_f, sec_f) = mgmt.fell_back;
        if cfg_f {
            server.log.push(now, format_args!("store: no readable configuration; factory values (Table A1-4)"));
        }
        if cal_f {
            server.log.push(now, format_args!("store: no readable calibration set; absent (tx bit 4 = 0)"));
        }
        if sec_f {
            server.log.push(now, format_args!("store: no readable secret; none set"));
        }
    }
    // Boot record at start (A1.8 U-6): the boot stage logged what it did (0068); a trial cannot
    // arm until confirmed.
    let slot_name = if mgmt.update.run.slot == g7250_layout::Slot::A { "A" } else { "B" };
    match mgmt.update.state {
        g7250_update::boot::UpdateState::RolledBack => {
            println!("net: running slot {} after a rollback", slot_name);
        }
        g7250_update::boot::UpdateState::Trial => {
            println!("net: trial boot of slot {}: arm refused (MAINTENANCE) until confirmed", slot_name);
        }
        g7250_update::boot::UpdateState::Normal => {}
    }
    p2.trial = mgmt.update.run.trial;
    let loop_start = crate::now_ms();
    let mut last_confirm_try: u64 = 0;
    println!("net: management listening on UDP {} (protocol {}.{})", m::PORT, m::VERSION_MAJOR, m::VERSION_MINOR);
    let mut mrx = [0u8; 1100];
    let mut mtx = [0u8; m::MAX_REPLY];

    let id = Identity { mac, ..id };
    let mut limit: RateLimit<16> = RateLimit::new(10, 50);
    let mut rx = [0u8; 1444];
    // A DUC I&Q datagram read and not yet handled (item 3; read_hp_drained).
    let mut held = DucHeld::new();
    let mut dropped_1024: u32 = 0;
    // B11.1: the reason of a discard logged at most once per second per port and reason: short
    // packets on 1024-1027 (slots 0-3, B11.3) and stale High Priority packets (slot 4, B11.6a).
    // Slots: 0-3 short packets on 1024-1027, 4 stale on 1027, 5-10 outside the subnet (B11.15).
    let mut drop_reasons = g7250_radio::mgmt::DropReasons::<11>::new();
    let mut answered: u32 = 0;
    let mut last_link = link;
    // The longest pass that handled a P2 packet, µs (GET_STATS `busy_pass_max_us`): the
    // margin of 0054 (High Priority packets 1 ms apart, two held by the CH394) needs every busy
    // pass well under 2 ms.
    let mut busy_pass_max_us: u64 = 0;
    // The longest pass that goes on to the idle sleep (GET_STATS idle_pass_max_us; 0054).
    let mut idle_pass_max_us: u64 = 0;
    // When a busy pass last went on to the loop's tail (mgmt::busy_tail_due).
    let mut busy_tail_ms: Option<u64> = None;
    // The longest time of each step of a pass, us (the console's load line, step_*_us; STEP_NAMES),
    // and the High Priority packets read (GET_STATS hp_rx; 0058).
    let mut steps = [0u64; g7250_radio::mgmt::STEPS];
    // The step maxima as the last load line printed them (steps_before_reset).
    let mut printed_steps = [0u64; g7250_radio::mgmt::STEPS];
    // When the console's load line is next due (0: at the first idle pass, so once at start).
    let mut last_load_ms: Option<u64> = None;
    let mut keyed_lines = g7250_radio::mgmt::KeyedLines::new();
    let mut hp_rx: u64 = 0;
    // Unprobed link-local claims already written to the log.
    let mut unprobed_logged: u32 = 0;
    // A commanded reset whose reply waits for RF gone (A1.9 step 2; fw-m2's G1, G2): its reason,
    // the start of the wait (the unkey, in the pass of the command's receipt), and whether its
    // reply went out already (a key that came after it is unkeyed and waited for again; B1).
    let mut reset_wait: Option<(g7250_radio::mgmt::Reason, u64, bool)> = None;
    loop {
        // One executor round at the start of every pass, whichever path came back here: a stream
        // that keeps a socket busy (DUC I&Q on 1029, a flood on 1024 or 7251) makes every pass a
        // handled one, and with no await on that path the net task never gave the executor back,
        // so the watchdog task (main.rs, the IWDG's only feeder) never ran and the MCU reset 2 s
        // into the stream (emu's 0142 runs, ek42 on 438ef563 and 5a33f2a7). The round costs the
        // other tasks' own short steps (the watchdog's is the safe-state check).
        // The net task's busy stretch ends before the round and starts again after it (P4-c).
        crate::wakes::net_busy_stop();
        embassy_futures::yield_now().await;
        let pass_start = crate::now();
        crate::wakes::net_busy_start();
        // A CH394 reset in the last pass, from any path: the session ends first (fw-m4 on 0132).
        chip_reset_link_down(p2, &mut last_link);
        pass_begin();
        crate::wakes::count(crate::wakes::Net::Passes, 1);
        // Console bytes into the USART FIFO (never waits): the loop may not yield for a while.
        g7250_board::console::pump();
        // HIS 40 (`8de5214c`): a SEND on any socket that ends neither by SEND_OK nor by TIMEOUT
        // within SEND_END_MS: the chip is reset (fw-m2's B1 on f56be006). One status read for
        // each socket the driver holds a SEND under way on; a TIMEOUT found here is counted lost.
        let mut under_way = [false; g7250_ch394::SOCKETS as usize];
        for (n, u) in under_way.iter_mut().enumerate() {
            if chip.send_pending(n as u8) {
                *u = matches!(chip.send_done(n as u8), Ok(false));
            }
        }
        if let Some(n) = send_watch.pass(under_way, chip.sends, crate::now_ms()) {
            println!("net: a SEND on socket {} has not ended within {} ms", n, g7250_radio::dhcp_client::SEND_END_MS);
            before_chip_reset(&mut chip, p2).await;
            if !recover_chip(&mut chip, &mut dhcp_borrowed).await {
                net_task_ends();
                return;
            }
            // The session ends now, before the next pass's first send (fw-m4 on 0132).
            chip_reset_link_down(p2, &mut last_link);
            continue;
        }
        // B11.15: the subnet is the address and netmask in force this pass.
        p2.subnet.set(cfg.ip, cfg.mask);
        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        // Session watchdog and status first, on every pass, so that no branch below can delay
        // the standby beyond B5.6's 1100 ms (T-B5-10).
        flash_failures(server);
        p2_notes(p2, server);
        // 0121: a waiting Set IP store write, once 60 s have passed and no P2 session runs (B2.3:
        // no flash work of its own during a session).
        let now_ms = crate::now_ms();
        if let Some(w) = set_ip_writes.poll(now_ms, p2.session.running()) {
            match crate::mgmt_init::store_set_ip(mgmt, &w) {
                Ok(true) => {
                    // The end of the write, rounded up: the next one a full 60 s after it (0121).
                    set_ip_writes.wrote(netcfg::write_end_ms(crate::now().as_micros()));
                    server.log.push(now_ms, format_args!("Set IP: address {} stored (written after the 60 s)", ip_str(w.ip).as_str()));
                }
                Ok(false) => {}
                Err(msg) => {
                    println!("net: FAULT store write failed ({})", msg);
                    server.log.push(now_ms, format_args!("store write failed ({msg}); old values kept"));
                }
            }
            flash_failures(server);
        }
        p2.sync_faults(&mut chip, crate::now_ms());
        // 0105: a session end or a fault entry cleared the TX core's measurement flag.
        #[cfg(feature = "measurement")]
        crate::measurement::sync(p2, server, &mgmt.config);
        // 0125 (a): a test state of RF_PATH_TEST ends at a session start or a fault entry, and
        // 2 s after its last request (a repeat answered from the stored reply is no request).
        #[cfg(feature = "measurement")]
        if let Some(o) = rf_out.as_deref_mut() {
            if server.rf_path_end_if(p2.session.running(), crate::fault::now().active(), o) {
                println!("net: RF path test ended (session start or fault)");
            } else if server.rf_path_poll(crate::now_ms(), o) {
                println!("net: RF path test ended (2 s after the last request)");
            }
        }
        let t = crate::now();
        chip_reset_link_down(p2, &mut last_link);
        p2.tick(&mut chip, crate::now_ms());
        step(&mut steps, 0, t);
        // The DDC0 slot (one packet at most, ddc::DDC0_PER_SLOT) only after a check that ended
        // finding 1027 and 1029 empty (read_hp_drained), and a check right after it: a packet
        // that arrives during the slot is read out within 2 ms of its arrival, its read included
        // (0054 item 2, 0141 item 2; spec bca3978f; host model in radio tests/read_bounds.rs).
        if read_hp_drained(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps).1 {
            p2.ddc0_slot(&mut chip);
            read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        }
        // The tick's sends, a stretch of their own between two checks (P2::tick_sends; 0054).
        let t = crate::now();
        p2.tick_sends(&mut chip, crate::now_ms());
        step(&mut steps, 11, t);
        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        // The tick's key path part and its DUC and limits part, each a stretch of its own between
        // two checks (P2::tick_key, P2::tick_limits; 0054).
        let t = crate::now();
        p2.tick_key(&mut chip, crate::now_ms());
        step(&mut steps, g7250_radio::mgmt::STEP_TICK_KEY, t);
        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        let t = crate::now();
        p2.tick_limits(&mut chip, crate::now_ms());
        step(&mut steps, g7250_radio::mgmt::STEP_TICK_LIMITS, t);
        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        // A late unasked record: the rest one part at a time, 1027 read between (0059; 0054).
        while p2.record_catch_up(&mut chip, crate::now_ms()) {
            read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
        }
        // DHCP after the power-on exchange (A1.11), also on every pass: no traffic on the other
        // sockets can hold a borrow of socket 7 past its 2 s (0041).
        if let Some(c) = dhcpc.as_mut() {
            let t = crate::now();
            let mut stuck = false;
            let mut lease = None;
            let relink_now = dhcp_step(&mut chip, c, &mut dhcp_borrowed, &mut take_gates, &mut stuck, &mut cfg, &mut lease, &mut mrx, crate::now_ms());
            // A renewal or rebinding with another address or netmask (A1.11a): the session ends,
            // and the new address is taken only after RF is gone (T-A1-35).
            if let Some(new) = lease {
                address_change(&mut chip, p2).await;
                let _ = chip.set_ip(new.ip, new.mask, new.gateway);
                print_cfg(&new, if new.ip[..2] == [169, 254] { Source::LinkLocal } else { Source::Dhcp });
                cfg = new;
            }
            if stuck {
                // HIS 40 (`8de5214c`): a SEND on socket 7 that does not end: the chip is reset.
                before_chip_reset(&mut chip, p2).await;
                if !recover_chip(&mut chip, &mut dhcp_borrowed).await {
                    net_task_ends();
                    return;
                }
                // The session ends now, before the next pass's first send (fw-m4 on 0132).
                chip_reset_link_down(p2, &mut last_link);
                continue;
            }
            step(&mut steps, 1, t);
            read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
            if relink_now {
                // Lease end or DHCPNAK: the link-local address is probed again (0049).
                claim.restart(crate::now_ms());
                if !relink(&mut chip, &mut claim, p2, &mut dhcpc, &mut cfg, &mut dhcp_borrowed).await {
                    net_task_ends();
                    return;
                }
                continue;
            }
        }
        // Trial boot: self-confirmation by the criterion of 0044 (network up: this loop runs only
        // then). The 60 s limit is in the main task. A failed write is tried again once a second.
        if mgmt.update.run.trial {
            let now = crate::now_ms();
            if crate::update::may_confirm(now, loop_start) && now.saturating_sub(last_confirm_try) >= 1000 {
                last_confirm_try = now;
                let confirmed = mgmt.update.confirm(mgmt.store.as_mut(), now, loop_start);
                // The confirmation writes flash: exempt from the 1027 bound (B2.3; 0054).
                p2.hp_gap.restart(crate::now().as_micros(), p2.session.running());
                if confirmed {
                    p2.trial = false;
                    mgmt.identify.update_state = 0;
                    server.log.push(now, format_args!("trial image confirmed itself"));
                    println!("net: trial image confirmed (slot {})", slot_name);
                }
            }
        }
        // The listed limits that act on their own, before this pass reads a management request:
        // one that fell due during the flash work of the previous request acts first (0073 point
        // 2). The trial's 60 s (A1.8): as in the main task.
        if crate::update::trial_state().limit_due(crate::now_ms()) {
            steps_before_reset(&mut steps, &printed_steps, p2);
        }
        crate::trial_limit();
        // A commanded reset waiting for RF gone (A1.9 step 2), at each pass, while the key path's
        // passes run the unkey and RX goes on: RF gone, the held reply (0) goes out, then the
        // relays and the reset (steps 3-5); at t_reset_wait with RF still present, no reset: 59,
        // RF_NOT_KEYED entered or kept, logged ("RF not gone"; fw-m2's G1, G2).
        // Not while socket 7 is lent to DHCP (at most 2 s; 0041): the reply goes on socket 7.
        // So the wait is not judged during a borrow (fw-m2's R1 on 18f98451): the 59 can come up
        // to about 2 s after t_reset_wait, and RF that goes after t_reset_wait but before the
        // borrow ends gives the reset instead of the refusal A1.9 asks for. That is safe (the
        // reset still waits for RF gone), but not the rule to the letter.
        if let Some((reason, since, replied)) = reset_wait
            && !dhcp_borrowed
        {
            let now = crate::now_ms();
            let keyed = p2.key.keyed().is_some() || p2.tx.keyed().is_some();
            match g7250_radio::mgmt::reset_wait(since, now, crate::rf_gone_for_reset(keyed)) {
                g7250_radio::mgmt::ResetWait::Wait => {}
                g7250_radio::mgmt::ResetWait::Reply => {
                    // No `reset_wait = None` here: the arm ends in safe_reset (it never returns)
                    // or sets the wait anew below (the gate's board clippy: an assignment never
                    // read).
                    if !replied && let Some((to, n)) = server.release_reset_reply(&mut mtx) {
                        if chip.udp_send(SOCK_MGMT, to.0, to.1, &mtx[..n]).is_ok() {
                            take_gates[0].note_send(chip.sends[SOCK_MGMT as usize], crate::now_ms());
                        }
                        server.reply_sent(to, crate::now_ms());
                    }
                    crate::after_ms(20).await; // let the reply leave the CH394
                    // Again right before the reset (fw-m2's B1): the main task runs during the
                    // 20 ms, and a key started after the unkey (an arm and an edge read during
                    // the wait) must not be under way at the reset (A1.9: "The reset MUST NOT
                    // start before RF is gone"; HIS-13). Then unkey and disarm again and wait
                    // for RF gone anew, the reply already out.
                    if crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some()) {
                        steps_before_reset(&mut steps, &printed_steps, p2);
                        crate::safe_reset(mgmt, reason);
                    }
                    let now = crate::now_ms();
                    p2.disarm_for_maintenance(&mut chip, now);
                    println!("net: keyed again during the reset's wait; unkeyed, waiting for RF gone");
                    server.log.push(now, format_args!("reset waits again: keyed after the unkey"));
                    reset_wait = Some((reason, now, true));
                }
                g7250_radio::mgmt::ResetWait::Refuse => {
                    // With the reply out already (B1) no second reply: refuse_reset only ends
                    // the reset and logs it.
                    reset_wait = None;
                    let _ = crate::fault::raise(g7250_safety::fault::code::RF_NOT_KEYED);
                    println!("net: reset refused: RF present (not gone within t_reset_wait)");
                    if reason == g7250_radio::mgmt::Reason::UpdateAbandoned {
                        server.log.push(now, format_args!("restart after an abandoned update refused: RF present"));
                    }
                    let refused = server.refuse_reset(now, &mut mtx);
                    // After the 59 the fault state rejects an arm (IN_FAULT; spec 976e69e1).
                    p2.reset_under_way = server.reset_under_way();
                    if let Some((to, n)) = refused {
                        if chip.udp_send(SOCK_MGMT, to.0, to.1, &mtx[..n]).is_ok() {
                            take_gates[0].note_send(chip.sends[SOCK_MGMT as usize], crate::now_ms());
                        }
                        server.reply_sent(to, crate::now_ms());
                    }
                }
            }
        }
        // An update without an update command for 10 min is abandoned (A1.8; T-A1-34, T-A1-46):
        // staging discarded, logged, restart into the running image (no RF in this build).
        // It follows A1.9's rule without a reply (T-A1-37): with RF not gone it waits as a
        // commanded reset does (reset_wait above), and at t_reset_wait it does not restart: logged,
        // the radio stays in the update state and in fault.
        if mgmt.update.stager.abandoned(crate::now_ms()) {
            mgmt.update.stager.abort(crate::now_ms());
            println!("net: update abandoned (10 min); restarting into the running image");
            if crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some()) {
                steps_before_reset(&mut steps, &printed_steps, p2);
                crate::safe_reset(mgmt, g7250_radio::mgmt::Reason::UpdateAbandoned);
            }
            if reset_wait.is_none() {
                reset_wait = Some((g7250_radio::mgmt::Reason::UpdateAbandoned, crate::now_ms(), true));
            }
        }
        // A deferred DDC0 datagram first: an error in its TX_WR or SEND write is counted in lost
        // and failed_deferred (the DDC0 path counts it as its own), not a receive error (fw-m2's
        // H2 on b8425c86).
        let _ = chip.complete();
        match chip.udp_recv(SOCK_DISCOVERY, &mut rx) {
            // General packet on 1024: byte 4 = 0x00 (B11.4; Table B11-1).
            Ok(Some(d)) if d.len >= 5 && rx[4] == 0x00 && d.src_port != discovery::PORT => {
                let now = crate::now_ms();
                let t = crate::now();
                p2.cnc(&mut chip, (d.src_ip, d.src_port), g7250_radio::session::CnC::General, &rx[..d.len], now);
                step(&mut steps, 7, t);
                read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                pass_end(g7250_radio::mgmt::PassKind::General, crate::since(pass_start).as_micros());
            }
            Ok(Some(d)) => {
                let now = crate::now_ms();
                // The decision (discovery::on_1024, host-tested: B2.4-a, B3.1-c, B3.2-d, B3.9-b, -c,
                // -g, -h, -l); the sends, the rate limit and the reconfiguration are made here.
                match discovery::on_1024(&rx[..d.len], (d.src_ip, d.src_port), mac, &cfg) {
                    Action1024::Reply { .. } => {
                        if limit.allow(d.src_ip, d.src_port, now) {
                            // Byte 4: 0x03 while running for another host, or while level 2 is
                            // active (B3.4, B3.1); there is no level 2 before gate G6.
                            let st = discovery::status(p2.discovery_from((d.src_ip, d.src_port)), false);
                            let r = discovery::reply(&id, st);
                            if chip.udp_send(SOCK_DISCOVERY, d.src_ip, d.src_port, &r).is_ok() {
                                answered = answered.wrapping_add(1);
                                server.stats.discovery_answered += 1;
                                println!("net: discovery from {}:{} answered ({})", ip_str(d.src_ip).as_str(), d.src_port, answered);
                            }
                        }
                    }
                    // B3.9. The CH394 does not report the destination address of a datagram, so a
                    // limited broadcast cannot be told from a unicast or directed one (spec
                    // question SQ-F2-2). Interim rule: accept from inside the subnet, or from
                    // anywhere while on a link-local address (on_1024).
                    Action1024::SetIpIgnored => {
                        println!("net: Set IP from {} outside the subnet ignored", ip_str(d.src_ip).as_str());
                        server.stats.set_ip_ignored += 1;
                    }
                    Action1024::SetIp { ip, want, dhcp, .. } => {
                        {
                            // Logged with its source, which is not visible on the wire (B3.9; A1.7;
                            // 0008 L-2). Always applied and logged; the rate limit of B3.2 and
                            // B11.14 may drop only its Discovery reply (spec 4502f42).
                            println!("net: Set IP {} from {}:{}", ip_str(ip).as_str(), ip_str(d.src_ip).as_str(), d.src_port);
                            server.log.push(now, format_args!("Set IP {} from {}:{}", ip_str(ip).as_str(), ip_str(d.src_ip).as_str(), d.src_port));
                            if limit.allow(d.src_ip, d.src_port, now) {
                                let r = discovery::reply(&id, Status::Available);
                                let _ = chip.udp_send(SOCK_DISCOVERY, d.src_ip, d.src_port, &r);
                            }
                            // The netmask and gateway applied (B3.9 "Netmask and gateway after Set
                            // IP"; A1.7); 0.0.0.0 selects DHCP, which brings its own. The text is
                            // netcfg::SetIpApplied's, host-tested (B3.9-m).
                            server.log.push(now, format_args!("{}", netcfg::SetIpApplied { mask: want.mask, gateway: want.gateway, dhcp }));
                            // A new address ends a running session (A1.6; B3.9;
                            // SESSION_CHANGED, Table A3-1 event 9) and nothing is carried over.
                            // While armed this dropped the arm (SESSION_CHANGED), so the store
                            // write below is no flash work while armed (B2.3; 0055).
                            address_change(&mut chip, p2).await;
                            // Stored as the C-1 items (B3.9; T-B3-25), with the stored items before
                            // it kept for the fall-back of A1.6 C-4. A failed write is logged as
                            // for SET_CONFIG; the address is applied all the same (B3.9: no
                            // preconditions; the reply has gone).
                            // 0121: at most one Set IP store write per 60 s; one within 60 s waits and
                            // the newest is written when they have passed (a start before that uses
                            // the address last stored).
                            let before = mgmt.config.clone();
                            prev_stored = match set_ip_writes.set_ip(now, want) {
                                Some(w) => match crate::mgmt_init::store_set_ip(mgmt, &w) {
                                    Ok(true) => {
                                        // The end of the write, rounded up (0121; emu ek30).
                                        set_ip_writes.wrote(netcfg::write_end_ms(crate::now().as_micros()));
                                        Some(before)
                                    }
                                    Ok(false) => None,
                                    Err(msg) => {
                                        println!("net: FAULT store write failed ({})", msg);
                                        server.log.push(now, format_args!("store write failed ({msg}); old values kept"));
                                        None
                                    }
                                },
                                None => {
                                    server.log.push(now, format_args!("Set IP: store write waits (at most one per 60 s)"));
                                    None
                                }
                            };
                            flash_failures(server);
                            close_all(&mut chip).await;
                            prev_cfg = Some(configured);
                            configured = want;
                            let (c, s, d) = configure(&mut chip, mac, want, &mut claim).await;
                            cfg = c;
                            dhcpc = d;
                            dhcp_borrowed = false;
                            print_cfg(&cfg, if s == Source::Static { Source::SetIp } else { s });
                            // DHCP may have borrowed socket 7 (A1.11): reopen everything.
                            if crate::p2::P2::open(&mut chip).is_err() || chip.udp_open(SOCK_MGMT, m::PORT).is_err() {
                                println!("net: FAULT cannot reopen the P2 and management ports");
                                net_task_ends();
                                return;
                            }
                        }
                    }
                    Action1024::Nothing => {}
                    Action1024::FromPort1024 => {
                        dropped_1024 = dropped_1024.wrapping_add(1);
                        server.stats.discovery_from_port_1024 += 1;
                    }
                }
                server.stats.discovery_dropped_rate = limit.dropped as u64;
            }
            Ok(None) => {
                // P2 sockets: DDC-specific, DUC-specific, High Priority, DUC I&Q, registers.
                let mut handled = false;
                // The pass of session::P2_PASS: 1027 checked before and after every other entry,
                // every other entry one datagram, so at most one datagram (up to 1444 bytes, about
                // 0.75 ms over SPI) is read between two checks of 1027 (B2.3 "High Priority
                // bursts"; 0054). The High Priority and DUC I&Q sockets are still emptied every
                // pass (two datagrams each, T-B5-20): DUC I&Q has two entries.
                for (s, per_pass) in g7250_radio::session::P2_PASS {
                    use g7250_radio::session::{CnC, P2Socket};
                    let (sock, kind) = match s {
                        P2Socket::HighPriority => (crate::p2::S1027, Some(CnC::HighPriority)),
                        P2Socket::DdcSpecific => (crate::p2::S1025, Some(CnC::DdcSpecific)),
                        P2Socket::DucSpecific => (crate::p2::S1026, Some(CnC::DucSpecific)),
                        P2Socket::DucIq => (crate::p2::S1029, None),
                        P2Socket::Registers => (crate::p2::S7250, None),
                    };
                    // Keyed: the 1 ms status packet when due, before every entry, so that a pass
                    // that reads two DUC I&Q datagrams (about 1.5 ms over SPI) does not hold it
                    // back to the tick at the pass's end (B9.4; T-B9-01, emu on 1aa884f7).
                    p2.status_keyed(&mut chip);
                    // Each 1027 entry is a whole check: 1027, and 1029 with 1027 again after each
                    // datagram (read_hp), so between two checks of either lies at most the one
                    // datagram of the entry before (0054, 0141; ddc::READ_START_US).
                    if sock == crate::p2::S1027 {
                        handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                        continue;
                    }
                    // DDC0 first (0142 item 2): 1029 only through read_hp, one datagram per check
                    // at most and none while a DDC0 packet's worth waits.
                    if sock == crate::p2::S1029 && p2.ddc0_first() {
                        continue;
                    }
                    // Item 3: keyed beside a DUC stream, the entry reads 1029 overlapped, through
                    // read_hp; otherwise a held datagram is handled before this entry's reads.
                    if sock == crate::p2::S1029 {
                        if duc_overlap(p2, false) {
                            handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                            continue;
                        }
                        duc_flush(&mut chip, p2, &mut held, &mut steps);
                    }
                    for _ in 0..per_pass {
                        let t = crate::now();
                        // Only the bytes the firmware parses are read over SPI (0054); the chip
                        // moves past the whole datagram, and the rest of the buffer is zeroed so
                        // that the packet keeps its length for the checks.
                        let want = match sock {
                            crate::p2::S1027 => g7250_radio::session::HP_BYTES_USED,
                            crate::p2::S1025 => g7250_radio::session::DDC_BYTES_USED,
                            // The sequence number alone while TX is not armed (duc_want; 0142).
                            crate::p2::S1029 => duc_want(p2, rx.len()),
                            _ => rx.len(),
                        };
                        let Ok(Some(mut d)) = chip.udp_recv(sock, &mut rx[..want]) else { break };
                        if d.truncated > 0 && want < rx.len() {
                            let full = (d.len + d.truncated).min(rx.len());
                            rx[d.len..full].fill(0);
                            d.len = full;
                        }
                        let i = match sock {
                            crate::p2::S1027 => {
                                hp_rx += 1;
                                2
                            }
                            crate::p2::S1025 => 3,
                            crate::p2::S1026 => 4,
                            crate::p2::S1029 => 5,
                            _ => 6,
                        };
                        let now = crate::now_ms();
                        let from = (d.src_ip, d.src_port);
                        // A 1029 datagram's read and its handling apart (step 5, STEP_DUC_HANDLE).
                        let handle = crate::now();
                        match (sock, kind) {
                            (_, Some(k)) => p2.cnc(&mut chip, from, k, &rx[..d.len], now),
                            (crate::p2::S7250, None) => {
                                // 0125 (a), M4 step 3 note: a test state ends at a session's start
                                // before any arm write, and an arm comes only in a register packet:
                                // ended here if a session runs (or a fault holds), whichever packet
                                // started it in this pass.
                                #[cfg(feature = "measurement")]
                                if let Some(o) = rf_out.as_deref_mut()
                                    && server.rf_path_end_if(p2.session.running(), crate::fault::now().active(), o)
                                {
                                    println!("net: RF path test ended (session start or fault)");
                                }
                                p2.register_packet(&mut chip, from, &rx[..d.len], now)
                            }
                            // DUC I&Q (B10.7): the FIFO, or discarded whole and counted.
                            (crate::p2::S1029, None) => p2.duc_iq(&mut chip, from, &rx[..d.len], want == rx.len(), now),
                            _ => {}
                        }
                        if sock == crate::p2::S1029 {
                            step_us(&mut steps, 5, (handle - t).as_micros());
                            step(&mut steps, g7250_radio::mgmt::STEP_DUC_HANDLE, handle);
                        } else {
                            step(&mut steps, i, t);
                        }
                        handled = true;
                    }
                }
                let t = crate::now();
                chip_reset_link_down(p2, &mut last_link);
                p2.tick(&mut chip, crate::now_ms());
                step(&mut steps, 0, t);
                // As at the pass's top: the DDC0 slot only after a check that ended finding 1027
                // and 1029 empty, and a check right after it (0054, 0141).
                let (read, drained) = read_hp_drained(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                handled |= read;
                if drained {
                    p2.ddc0_slot(&mut chip);
                    handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                }
                // The tick's sends between two checks, as at the pass's top.
                let t = crate::now();
                p2.tick_sends(&mut chip, crate::now_ms());
                step(&mut steps, 11, t);
                handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                // As at the pass's top: the tick's other two parts, each between two checks.
                let t = crate::now();
                p2.tick_key(&mut chip, crate::now_ms());
                step(&mut steps, g7250_radio::mgmt::STEP_TICK_KEY, t);
                handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                let t = crate::now();
                p2.tick_limits(&mut chip, crate::now_ms());
                step(&mut steps, g7250_radio::mgmt::STEP_TICK_LIMITS, t);
                handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                while p2.record_catch_up(&mut chip, crate::now_ms()) {
                    handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                }
                // A busy pass ends here, but every mgmt::BUSY_TAIL_MS one goes on to the tail (the
                // stats, the load line, a management request, the chip's flags, the link), so a
                // stream that keeps every pass busy leaves none of them unserved (emu's T-B10-55
                // run on 1c2f46b2). Its tail is measured from here: the pass before it is in
                // busy_pass_max_us.
                let tail_start = if handled {
                    let busy_us = crate::since(pass_start).as_micros();
                    busy_pass_max_us = busy_pass_max_us.max(busy_us);
                    pass_end(g7250_radio::mgmt::PassKind::Busy, busy_us);
                    let now = crate::now_ms();
                    if !g7250_radio::mgmt::busy_tail_due(busy_tail_ms, now) {
                        continue;
                    }
                    pass_begin();
                    busy_tail_ms = Some(now);
                    crate::now()
                } else {
                    pass_start
                };
                // Counters of the key path for GET_STATS (Table B10-1, B10.5a item 1).
                server.stats.net_busy_pass_max_us = busy_pass_max_us;
                server.stats.hp_gap_max_us = p2.hp_gap.max_us;
                server.stats.hp_gap_duc_max_us = p2.hp_gap.duc_max_us;
                let unprobed = UNPROBED_CLAIMS.load(core::sync::atomic::Ordering::Relaxed);
                server.stats.ll_unprobed = unprobed as u64;
                server.stats.console_dropped = g7250_board::console::DROPPED.load(core::sync::atomic::Ordering::Relaxed) as u64;
                server.stats.hp_rx = hp_rx;
                for (i, (w, b)) in crate::wakes::rates().iter().enumerate() {
                    server.stats.wakes_per_s[i] = *w as u64;
                    server.stats.busy_us_per_s[i] = *b as u64;
                }
                let k = g7250_board::persist::get();
                server.stats.fault_entries = k.entries.map(|v| v as u64);
                server.stats.resets = k.resets.map(|v| v as u64);
                p2_steps(&mut steps, p2);
                server.stats.steps = steps;
                for (s, v) in server.stats.pass_per_s.iter_mut().zip(crate::wakes::net_rates()) {
                    *s = v as u64;
                }
                // The step maxima and the per-second loads, on the console once at start, then
                // every 60 s, every 10 s while DDC0 streams (no longer in GET_STATS, which had no
                // room for them; openg7250, 10 and 12 Dec; mgmt::load_report_due), and at every
                // roll while keyed and the first after (mgmt::KeyedLines; keyed 48's (b')).
                let now_load = crate::now_ms();
                let keyed_due = keyed_lines.due(p2.transmitting(), crate::wakes::rolls());
                if keyed_due || g7250_radio::mgmt::load_report_due(last_load_ms, now_load, crate::rx::on()) {
                    last_load_ms = Some(now_load);
                    keyed_lines.printed(p2.transmitting(), crate::wakes::rolls());
                    // This line's period of the limits gap, then a new one (reset at each line).
                    server.stats.limits_gap_max_us = crate::telemetry::take_limits_gap_max_us() as u64;
                    load_line(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps, &server.stats);
                    printed_steps = server.stats.steps;
                }
                if unprobed != unprobed_logged {
                    unprobed_logged = unprobed;
                    server.log.push(crate::now_ms(), format_args!("link-local {} used without a complete RFC 3927 probe ({} times)", ip_str(cfg.ip).as_str(), unprobed));
                }
                // IDENTIFY tag 24: only while the address in use is that unprobed link-local one.
                mgmt.identify.ll_unprobed = cfg.ip[..2] == [169, 254] && LL_UNPROBED_NOW.load(core::sync::atomic::Ordering::Relaxed);
                server.stats.net_send_dropped = chip.dropped_busy.iter().map(|&n| n as u64).sum();
                server.stats.chip_long_polls = chip.long_polls as u64;
                server.stats.spi_dma_stuck = SPI_DMA_STUCK.load(core::sync::atomic::Ordering::Relaxed) as u64 + LEAN_STUCK.load(core::sync::atomic::Ordering::Relaxed) as u64;
                // A clamped hang delay or keyer speed is logged (A1.7) with the text of Table B10-1
                // and B10.5a item 1, once per rise of its counter (not once per packet).
                if p2.key.cw_hang_clamped > server.stats.cw_hang_clamped {
                    server.log.push(crate::now_ms(), format_args!("p2: CW hang delay {} clamped to 2000", p2.key.cw_hang_last));
                }
                if p2.key.cw_speed_clamped > server.stats.cw_speed_clamped {
                    server.log.push(crate::now_ms(), format_args!("p2: CW speed {} used as 60", p2.key.cw_speed_last));
                }
                server.stats.cw_hang_clamped = p2.key.cw_hang_clamped;
                server.stats.cw_speed_clamped = p2.key.cw_speed_clamped;
                server.stats.takeovers = p2.takeovers;
                // Table M-6 (0074): the P2 side's counters, and the discards per port.
                server.stats.cap_rate_drop = p2.dropped_record;
                server.stats.notowner_drop = p2.dropped_not_owner;
                server.stats.reg7250_drop = p2.dropped_reg_from_7250;
                server.stats.duc_foreign = p2.duc_foreign;
                server.stats.duc_not_tx = p2.duc_not_tx;
                server.stats.gap_1027 = p2.gaps_1027.count;
                server.stats.gap_1029 = p2.gaps_1029.count;
                let (cw, fifo) = p2.duc_drops();
                server.stats.duc_cw_drop = cw;
                server.stats.duc_fifo_drop = fifo;
                // Decision 0130: the DDC0 loss-rule skips and the late sample-ready services.
                server.stats.rx_lost = p2.rx_lost();
                server.stats.rx_late = crate::rx::late_services() as u64;
                server.stats.drdy_gap_max_us = crate::rx::gap_max_us() as u64;
                server.stats.wdg_gap_max_ms = crate::update::watchdog_gap_max_ms() as u64;
                server.stats.trip_count = p2.regs.trip_count as u64;
                // B11.6a: stale, resynchronised and released High Priority packets (Table M-6); each
                // resynchronisation is logged (A1.7).
                // A stale packet also counts in drop_1027 (B11.1; Stats::set_hp_order).
                let o = &p2.key.order;
                for _ in 0..server.stats.set_hp_order(o.stale, o.resync, o.release) {
                    server.log.push(crate::now_ms(), format_args!("p2: High Priority numbering resynchronised (unnumbered again)"));
                }
                // Short C&C packets are discards of their port as well (B11.1, B11.3; 0078).
                let short = p2.session.short_by_port;
                server.stats.drop_port[0] = dropped_1024 as u64 + server.stats.discovery_dropped_rate + short[0];
                server.stats.set_short_drops(short);
                let now_ms = crate::now_ms();
                for (i, port) in g7250_radio::session::CNC_PORTS.iter().enumerate() {
                    if let Some(n) = drop_reasons.step(i, short[i], now_ms) {
                        server.log.push(now_ms, format_args!("p2: {n} short packet(s) on {port} discarded (B11.3)"));
                    }
                }
                if let Some(n) = drop_reasons.step(4, o.stale, now_ms) {
                    server.log.push(now_ms, format_args!("p2: {n} stale High Priority packet(s) on 1027 discarded (B11.6a)"));
                }
                server.stats.drop_port[4] = p2.duc_iq_ignored + cw;
                server.stats.drop_port[5] = p2.dropped_reg_from_7250 + p2.dropped_not_owner + p2.dropped_record + p2.dropped_reg_short;
                // B11.15: packets from outside the subnet, each a discard of its port (B11.1).
                let outside = p2.subnet.outside;
                server.stats.set_subnet_drops(outside, [true, false, false, false, true, true]);
                for (i, port) in g7250_radio::session::SUBNET_PORTS.iter().enumerate() {
                    if let Some(n) = drop_reasons.step(5 + i, outside[i], now_ms) {
                        server.log.push(now_ms, format_args!("p2: {n} packet(s) on {port} from outside the subnet discarded (B11.15)"));
                    }
                }
                // Management channel, socket 7 (not while lent to DHCP). While the unasked record
                // goes out in parts, a request waits in its socket (two or three passes), so that
                // no flash write delays a part beyond 50 ms (0059).
                if p2.record_pending() {
                    embassy_futures::yield_now().await;
                    continue;
                }
                if dhcp_borrowed {
                    // While DHCP has socket 7 (0041): the next pass in 2 ms for its exchange, but an
                    // arrival on any socket ends the wait at once (INT#), as in the sleep below, so
                    // port 1027 is still read within 2 ms (B2.3 "High Priority bursts"; 0054). Data
                    // already waiting means another pass now.
                    embassy_futures::yield_now().await;
                    if chip.rx_pending(0xFF).map_or(true, |m| m == 0) {
                        crate::wakes::net_sleep();
                        let due = crate::now() + embassy_time::Duration::from_millis(2);
                        // Keyed: the 1 ms status packet's due time if sooner, as in the sleep below
                        // (B9.4).
                        let due = p2.status_due_us().map_or(due, |t| due.min(embassy_time::Instant::from_micros(t)));
                        // A pending unkey's RF-gone time and a key's settle end, as in the sleep
                        // below (T-A3-76 on 987f7d80: the two longest unkeys in the renewal's
                        // borrow, the sleep's 2 ms taking neither); the pass's top then ticks.
                        let due = sleep_bound(p2, due);
                        // A DDC0 packet's worth waits: the next pass at once (ddc::Ddc0::backlog).
                        let due = if p2.ddc0_backlog() { crate::now() } else { due };
                        // No datagram's SEND waits over the sleep with its data still going in
                        // and the chip select low (fw-m2's D1 on 7055069e).
                        let _ = chip.complete();
                        // Nor a DUC I&Q datagram unhandled (item 3).
                        duc_flush(&mut chip, p2, &mut held, &mut steps);
                        let _ = embassy_futures::select::select3(int.wait_for_low(), Timer::at(due), crate::fault::WAKE.wait()).await;
                        let woke = crate::now();
                        p2.hp_gap.restart(woke.as_micros(), p2.session.running());
                    }
                    continue;
                }
                if let Ok(Some(d)) = chip.udp_recv(SOCK_MGMT, &mut mrx) {
                    // 1027 between the request's receipt and its handling, and again before the
                    // reply (B2.3 "High Priority bursts"; 0054): a management request is never one
                    // stretch without a read.
                    read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                    let now = crate::now_ms();
                    let t_mgmt = crate::now();
                    let mut ident = mgmt.identify;
                    crate::mgmt_init::other_slot(&mut ident, &mgmt.update);
                    ident.uptime_ms = now as u32;
                    ident.tx_arm_state = p2.tx.arm_state_reg();
                    ident.owner = p2.session.identify_owner();
                    let mut rng = |c: &mut [u8; 16]| crate::nv::rng_fill(c);
                    // GET_SENSORS_RAW (0098): the cached sensor words.
                    let mut raw_buf = [0u8; 5 + 5 * g7250_proto::mgmt::payload::SENSOR_RAW_LEN];
                    let raw_n = crate::telemetry::sensors_raw_reply(now, &mut raw_buf);
                    // Taken before the request's tick points: a tick can disarm or unkey but never
                    // arm (the arm is only regmap's TX_ARM write on 7250, which check_ticked never
                    // reads; pinned in forbidden.rs, gate 601 N1), so `armed` can only be stale
                    // toward armed, the stricter side for every check that reads it.
                    let p2_session = p2.session.running();
                    let armed = p2.tx.state() != g7250_safety::tx::ArmState::Disarmed;
                    // The request's tick points (Ctx::tick; gate on the net-task sections, 30 Dec):
                    // armed or keyed, the safety tick's check (1027, the key path, the limits) runs
                    // inside its handling, as between the passes' other parts.
                    let mut tick = || {
                        if p2.tx.state() != g7250_safety::tx::ArmState::Disarmed || p2.key.keyed_or_keying() {
                            check_ticked(&mut chip, p2, &mut rx, &mut hp_rx, &mut steps);
                        }
                    };
                    let mut ctx = Ctx {
                        now_ms: now,
                        own_ip: cfg.ip,
                        own_mask: cfg.mask,
                        identify: &ident,
                        config: &mgmt.config,
                        calibration: &mgmt.calibration,
                        rng: &mut rng,
                        secret: mgmt.secret.as_ref(),
                        p2_session,
                        armed,
                        c3_lost: mgmt.c3_lost,
                        update: &mut crate::update::Port { u: &mut mgmt.update, store: mgmt.store.as_mut() },
                        prx2_candidates: cfg!(feature = "prx2-candidate"),
                        sensors_raw: &raw_buf[..raw_n],
                        #[cfg(feature = "measurement")]
                        rf_path: rf_out.as_deref_mut().map(|o| o as &mut dyn g7250_radio::rf_path_test::Outputs),
                        #[cfg(feature = "measurement")]
                        in_fault: crate::fault::now().active(),
                        tick: Some(&mut tick),
                    };
                    // A datagram longer than the buffer arrives cut off; the header still decides
                    // (A1.4: 19 for a declared length above 1000, else 17 for the length mismatch).
                    let t_handle = crate::now();
                    let mut reply = server.handle((d.src_ip, d.src_port), &mrx[..d.len], &mut ctx, &mut mtx);
                    // An accepted SET_MEASUREMENT_FLAG goes to the TX core and the key path now, before
                    // this block can enter a fault (sync_faults below): that fault entry then clears
                    // it (Annex P), not the reverse (fw-m2's review of caa25f5). The sync below stays.
                    #[cfg(feature = "measurement")]
                    crate::measurement::sync(p2, server, &mgmt.config);
                    // The handling alone (step_mghandle_us; the measurement build's sync with it).
                    step(&mut steps, 12, t_handle);
                    // Keyed beside a DUC stream, 1029 is read between the request's parts too, not
                    // only at its receipt and before the reply (0152 (a): no step keeps 1029 waiting
                    // over about 1 ms; emu's count on 660a2a4e: two gap_1029 rises 1.3 ms after a
                    // GET_STATS answer, each request about 3.7 ms). The answers keep their order.
                    if p2.keyed_beside_duc() {
                        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                    }
                    // Arms get MAINTENANCE from a commanded reset's acceptance on (spec 976e69e1).
                    p2.reset_under_way = server.reset_under_way();
                    let mut store_failed = false;
                    // Store writes before the reply (A1.6: stored with a check value before it
                    // counts); network changes and resets after it (A1.6, A1.9). Those wait in
                    // `after` as small `Later`s, and the effects end with this block, before any
                    // await: the task's future holds no 1 KB effect across one (check-stack).
                    let mut after: heapless::Vec<Later, 4> = heapless::Vec::new();
                    // The stored items before a network change, for the fall-back of A1.6 C-4.
                    let before = server.effects.iter().any(|e| matches!(e, g7250_radio::mgmt::Effect::ApplyNetwork)).then(|| mgmt.config.clone());
                    // A request with effects writes flash, resets or starts an update: flash work,
                    // exempt from the 1027 bound (B2.3 "Flash work"; 0054).
                    let flash_work = !server.effects.is_empty();
                    // A SET_CONFIG while armed (its disarm effect first in the list): unkey and drop
                    // the arm, then the unkey sequence runs to RF gone before the store write, at most
                    // t_reset_wait (A3.9a items 1, 1a): a sector erase stalls the processor, and with it
                    // the sequence that takes the bias to 0 and releases SEND (B2.3 "Flash work": not
                    // while keyed; emu ek23 on b95e09d2: T-A1-30's C-3 change held both 1.328 s).
                    let disarm = match server.effects.first() {
                        Some(g7250_radio::mgmt::Effect::DisarmForMaintenance) => Some(g7250_safety::tx::DropReason::Maintenance),
                        Some(g7250_radio::mgmt::Effect::DisarmForAddressChange) => Some(g7250_safety::tx::DropReason::SessionChanged),
                        _ => None,
                    };
                    if let Some(r) = disarm {
                        let since = crate::now_ms();
                        p2.disarm_with(r, &mut chip, since);
                        if !rf_gone_wait(&mut chip, p2, since).await {
                            println!("net: store write after t_reset_wait with RF not gone");
                        }
                    }
                    for e in server.take_effects() {
                        // No flash work while TX is armed or keyed (B2.3 "Flash work"; 0055): a
                        // SET_CONFIG while armed, and a commanded reset (A1.9), unkey and drop the
                        // arm (MAINTENANCE) first, before any store write and before the reply.
                        if matches!(
                            e,
                            g7250_radio::mgmt::Effect::DisarmForMaintenance | g7250_radio::mgmt::Effect::Restart(_) | g7250_radio::mgmt::Effect::FactoryReset
                        ) {
                            p2.disarm_for_maintenance(&mut chip, crate::now_ms());
                        }
                        // An address change while armed: SESSION_CHANGED (A1.6 C-1; T-A1-30).
                        if matches!(e, g7250_radio::mgmt::Effect::DisarmForAddressChange) {
                            p2.disarm_with(g7250_safety::tx::DropReason::SessionChanged, &mut chip, crate::now_ms());
                        }
                        // Test build only: a P-RX-2 candidate (T-B6-28 route; 0060) goes to RAM for
                        // the next session and never to the store; a reset or a calibration write
                        // ends it. The FPGA bus gate stays as it is: without the permit DDC0 is
                        // still not offered.
                        #[cfg(feature = "prx2-candidate")]
                        if let g7250_radio::mgmt::Effect::SetCalibration(v) = &e {
                            if let Some(c) = g7250_radio::calset::candidate(v) {
                                println!("net: TEST P-RX-2 candidate in RAM (offset {}, rates {:#06b}); not stored", c.ddc0_offset, c.rate_mask());
                                p2.set_rx_cal(Some(c));
                                continue;
                            }
                        }
                        let cal_write = matches!(e, g7250_radio::mgmt::Effect::SetCalibration(_) | g7250_radio::mgmt::Effect::ClearCalibration);
                        let r = crate::mgmt_init::apply_stored(mgmt, e);
                        if cal_write {
                            // From the next session on (A1.12 item 3): P-RX-2 of the stored set.
                            p2.calibration_changed(mgmt.calibration.get(32..).unwrap_or(&[]));
                            mgmt.identify.tx_calibrated = p2.tx.record_tx_bit4(); // tag 20
                            #[cfg(feature = "emu-keys")]
                            {
                                let set = mgmt.calibration.get(32..).unwrap_or(&[]);
                                crate::emu_keys::tx_line(set, |a| println!("app: TEST {}", a));
                                crate::emu_keys::tx_line(set, |a| server.log.push(crate::now_ms(), format_args!("TEST {}", a)));
                            }
                        }
                        match r {
                            Ok(None) => {}
                            Ok(Some(later)) => {
                                if let Some(l) = Later::of(later) {
                                    let _ = after.push(l);
                                }
                            }
                            Err(msg) => {
                                // B2.3 "flash work that fails" (0065 point 2): the store keeps
                                // its old values (mgmt_init changes nothing before the write
                                // succeeds), the reply becomes 55, logged; INTERNAL_ERROR below.
                                println!("net: FAULT store write failed ({})", msg);
                                server.log.push(crate::now_ms(), format_args!("store write failed ({msg}); old values kept"));
                                store_failed = true;
                            }
                        }
                    }
                    if flash_work {
                        p2.hp_gap.restart(crate::now().as_micros(), p2.session.running());
                    }
                    if store_failed && reply.is_some() {
                        reply = server.fail_reply((d.src_ip, d.src_port), m::Status::VerificationFailed, &mut mtx);
                    }
                    flash_failures(server);
                    // Every compaction of this request (a store write, UPDATE_BEGIN's room), with
                    // its cause (0104 point 2).
                    log_compactions(mgmt, server);
                    // The new limits reach the key path before the reply (T-A1-30: "applies
                    // the limit and then replies"; A1.6, A1.9).
                    // A SET_CONFIG or FACTORY_RESET may have changed the region (A1.6 C-6).
                    p2.key.set_region(crate::mgmt_init::region_from_config(&mgmt.config));
                    // 0084 (a); under the measurement flag 50 MHz is not closed for its 0 W (0128).
                    let flag = p2.key.measurement();
                    p2.key.set_closed_bands(g7250_radio::mgmt::write::closed_bands(&mgmt.config, flag));
                    // With the measurement flag's cap in force: a configuration write under the flag keeps it
                    // (0105 item 4; key_band_limits).
                    p2.key.set_band_limits(g7250_radio::mgmt::write::key_band_limits(&mgmt.config, flag));
                    p2.regs.set_persistent_tx_time(g7250_radio::record::max_tx_time_ms(&mgmt.config)); // C-3 tag 7 (A3.4 rule 2)
                    p2.regs.set_persistent_fwd_power(g7250_radio::record::band_limits_mw(&mgmt.config)); // C-3 tag 8 (A3.4 rule 2; 0118)
                    let (s2, t3) = g7250_radio::record::c3_s2_t3(&mgmt.config);
                    p2.regs.set_persistent_s2_t3(s2, t3);
                    // And after the limits' update from the configuration (0152 (a), as above).
                    if p2.keyed_beside_duc() {
                        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                    }
                    // 0105: the measurement flag of this request, in a measurement build only.
                    #[cfg(feature = "measurement")]
                    crate::measurement::sync(p2, server, &mgmt.config);
                    p2.sync_faults(&mut chip, crate::now_ms());
                    // T-A1-38: the pushes of an unkey (TX_STATE, TX_ARM_STATE) leave before the
                    // reply; one still within B9.4's 1 ms of the last event packet goes after it.
                    if p2.events_waiting() {
                        if p2.keyed_beside_duc() {
                            // Keyed beside a DUC stream the 1 ms is waited out with checks, not a
                            // sleep, so 1029 is read through it (0152 (a); emu on f3857a77: gap_1029
                            // +1 with the GET_STATS answers). The same pushes, then the reply.
                            let until = crate::now() + embassy_time::Duration::from_millis(1);
                            while crate::now() < until {
                                read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                            }
                        } else {
                            // The sleep ends at a pending unkey's RF-gone time; the rest of the
                            // 1 ms is waited out with checks, the first of which ticks (T-A3-76 on
                            // 987f7d80; gate 531 N1).
                            let until = crate::now() + Duration::from_millis(1);
                            Timer::at(sleep_bound(p2, until)).await;
                            while crate::now() < until {
                                check_ticked(&mut chip, p2, &mut rx, &mut hp_rx, &mut steps);
                            }
                        }
                        p2.flush_before_reply(&mut chip, crate::now_ms());
                    }
                    // A1.9 step 2 (fw-m2's G1): a commanded reset accepted while RF is not gone (an
                    // unkey above still waiting for it) holds its reply until RF is gone, or
                    // until t_reset_wait refuses it with 59; the passes go on meanwhile (above).
                    let reset = after.iter().find_map(|l| if let Later::Reset(r) = l { Some(*r) } else { None });
                    if let Some(r) = reset
                        && reply.is_some()
                        && !crate::rf_gone_for_reset(p2.key.keyed().is_some() || p2.tx.keyed().is_some())
                    {
                        server.hold_reset_reply((d.src_ip, d.src_port));
                        reset_wait = Some((r, crate::now_ms(), false));
                        reply = None;
                        after.retain(|l| !matches!(l, Later::Reset(_)));
                    }
                    if let Some(n) = reply {
                        read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                        if chip.udp_send(SOCK_MGMT, d.src_ip, d.src_port, &mtx[..n]).is_ok() {
                            // A borrow's bound counts from this SEND (fw-m2's B1, B2 on fb569f9d).
                            take_gates[0].note_send(chip.sends[SOCK_MGMT as usize], crate::now_ms());
                        }
                        // The repeat window counts from the reply, after the flash work (0069).
                        server.reply_sent((d.src_ip, d.src_port), crate::now_ms());
                    }
                    for e in after {
                        match e {
                            Later::ApplyNetwork => {
                                // A SET_CONFIG network change supersedes a waiting Set IP write (0121).
                                set_ip_writes.cancel();
                                let want = crate::mgmt_init::network_from_config(&mgmt.config);
                                // Only another address closes the sockets: socket 7 stays open
                                // apart from DHCP borrows of at most 2 s (A1.2, A1.11; 0041).
                                let plan = netcfg::apply_plan(dhcpc.is_some(), &cfg, &want);
                                let old = core::mem::replace(&mut configured, want);
                                match plan {
                                    netcfg::Apply::Keep => continue,
                                    netcfg::Apply::Gateway => {
                                        let _ = chip.set_ip(want.ip, want.mask, want.gateway);
                                        cfg = want;
                                        print_cfg(&cfg, Source::Static);
                                        continue;
                                    }
                                    netcfg::Apply::StartDhcp => {
                                        // No address change in itself (A1.11; 0082): the address
                                        // in use stays, each exchange borrows socket 7 at most 2 s
                                        // (0041). A static address for at most 6 s, then the
                                        // link-local fall-back with its probe (dhcp_step, relink);
                                        // a link-local one with no limit and no probe. A lease is
                                        // an address change unless it keeps address and netmask.
                                        let static_held = cfg.ip[..2] != [169, 254];
                                        let ll = if static_held { claim.candidate() } else { cfg };
                                        let xid = u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]) ^ crate::now().as_ticks() as u32;
                                        dhcpc = Some(DhcpClient::start(mac, xid, ll, static_held, crate::now_ms()));
                                        dhcp_borrowed = false;
                                        continue;
                                    }
                                    netcfg::Apply::Reconfigure => {}
                                }
                                address_change(&mut chip, p2).await;
                                close_all(&mut chip).await;
                                prev_cfg = Some(old);
                                prev_stored = before.clone();
                                let (c, s, dc) = configure(&mut chip, mac, want, &mut claim).await;
                                cfg = c;
                                dhcpc = dc;
                                dhcp_borrowed = false;
                                print_cfg(&cfg, s);
                                if crate::p2::P2::open(&mut chip).is_err() || chip.udp_open(SOCK_MGMT, m::PORT).is_err() {
                                    println!("net: FAULT cannot reopen the P2 and management ports");
                                    net_task_ends();
                                    return;
                                }
                            }
                            Later::Reset(reason) => {
                                // Commanded reset (A1.9): unkeyed and disarmed (above, before the
                                // reply), RF gone (else the reply waits: reset_wait), reply sent, relays to
                                // the A3.6 state, then the reset. A factory reset writes the items of
                                // Table A1-4 only now, between steps 4 and 5 (A1.6a).
                                crate::after_ms(20).await; // let the reply leave the CH394
                                step(&mut steps, 8, t_mgmt);
                                steps_before_reset(&mut steps, &printed_steps, p2);
                                crate::safe_reset(mgmt, reason);
                            }
                            Later::UpdateStarted => {
                                // A1.8: the session ends, streams stop, arms get MAINTENANCE,
                                // until a restart.
                                p2.enter_update(crate::now_ms());
                            }
                        }
                    }
                    step(&mut steps, 8, t_mgmt);
                    read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);
                    continue;
                }
                if let Ok(g7250_ch394::Irq { flags: irq, unreach }) = chip.take_irq() {
                    if let Some(at) = unreach {
                        // An ICMP port unreachable ([CH394] GINT UNREACH, UNIP, UNPORT; HIS 40),
                        // its address and port read before the flag was cleared: for the owner's
                        // port counted and logged once; the session is only read (B11.9, B11.10).
                        if server.port_unreachable(&p2.session, at, crate::now_ms()) {
                            println!("net: ICMP port unreachable for the owner's port {}:{}", ip_str(at.0).as_str(), at.1);
                        }
                    }
                    if irq & g7250_ch394::common::IR_CONFLICT != 0 {
                        // Another host uses our address ([CH394] GINT IP_CONFLI): give it up at once,
                        // no defending ARP (RFC 3927 2.5 option (a)); each case an address change of
                        // A1.11a; every conflict logged (A1.11; 0049).
                        let now = crate::now_ms();
                        println!("net: address conflict on {}", ip_str(cfg.ip).as_str());
                        server.log.push(now, format_args!("address conflict on {}", ip_str(cfg.ip).as_str()));
                        let leased = dhcpc.as_ref().is_some_and(|d| d.lease().is_some_and(|l| l.0.ip == cfg.ip));
                        let plan = netcfg::on_conflict(leased, &cfg, &configured, prev_cfg);
                        if plan == netcfg::OnConflict::Decline {
                            // DHCPDECLINE, link-local, DHCP again (RFC 2131 3.1 item 5).
                            if let Some(d) = dhcpc.as_mut() {
                                let xid = d.xid;
                                if let Some((ip, srv)) = d.decline(now) {
                                    address_change(&mut chip, p2).await;
                                    send_decline(&mut chip, mac, xid, ip, srv).await;
                                    // The 10 s count from the DECLINE on the wire (0083 point 1).
                                    d.decline_sent(crate::now_ms());
                                    println!("net: DHCPDECLINE for {} sent; link-local, DHCP again in 10 s", ip_str(ip).as_str());
                                }
                            }
                            claim.restart(now);
                        } else if plan == netcfg::OnConflict::LinkLocalAgain {
                            claim.conflict(now);
                        } else if let netcfg::OnConflict::Previous(p) = plan {
                            // A static address: the previous configuration (A1.6 C-4), in mode
                            // and items, in RAM and in the store (GET_CONFIG). A previous DHCP
                            // mode comes up as at the start: DHCP, else the link-local fall-back.
                            println!("net: static address in conflict; back to the previous configuration");
                            server.log.push(now, format_args!("static address in conflict: previous configuration restored"));
                            address_change(&mut chip, p2).await;
                            // The arm is dropped above: the store write is no flash work while
                            // armed (B2.3; 0055).
                            // A Set IP address waiting for its store write is not written (0121).
                            set_ip_writes.cancel();
                            if let Some(v) = prev_stored.take() {
                                if let Err(msg) = crate::mgmt_init::restore_network(mgmt, &v) {
                                    println!("net: FAULT store write failed ({})", msg);
                                    server.log.push(now, format_args!("store write failed ({msg}); old values kept"));
                                }
                                flash_failures(server);
                            }
                            prev_cfg = None;
                            configured = p;
                            close_all(&mut chip).await;
                            let (c, s, dc) = configure(&mut chip, mac, p, &mut claim).await;
                            cfg = c;
                            dhcpc = dc;
                            dhcp_borrowed = false;
                            print_cfg(&cfg, s);
                            if crate::p2::P2::open(&mut chip).is_err() || chip.udp_open(SOCK_MGMT, m::PORT).is_err() {
                                println!("net: FAULT cannot reopen the P2 and management ports");
                                net_task_ends();
                                return;
                            }
                            continue;
                        } else {
                            // A static address with no previous configuration: link-local.
                            prev_cfg = None;
                            claim.restart(now);
                        }
                        if !relink(&mut chip, &mut claim, p2, &mut dhcpc, &mut cfg, &mut dhcp_borrowed).await {
                            net_task_ends();
                            return;
                        }
                        continue;
                    }
                }
                chip_reset_link_down(p2, &mut last_link);
                if let Ok(l) = chip.link()
                    && l != last_link {
                        println!("net: link {} Mbit/s", l.speed());
                        last_link = l;
                        p2.set_link(l); // a session ends on link loss or < 100 Mbit/s (B5.8)
                    }
                // The longest pass that goes on to the idle sleep, from its start to here, the
                // console's load line included: a 1027 packet that arrives meanwhile waits at most
                // this long for its read (0054; GET_STATS idle_pass_max_us; openg7250's (p3), 10
                // Dec). Its main receive step handled nothing, but read_hp's 1027 handling counts
                // here too (conservative; fw-m2's I1). Passes that left by continue above
                // (recover_chip, relink, a reconfiguration) are not measured (fw-m2's I2). A busy
                // pass's tail is measured from the tail's start (mgmt::BUSY_TAIL_MS).
                let tail_us = crate::since(tail_start).as_micros();
                idle_pass_max_us = idle_pass_max_us.max(tail_us);
                pass_end(g7250_radio::mgmt::PassKind::Tail, tail_us);
                server.stats.idle_pass_max_us = idle_pass_max_us;
                // Idle: sleep until the CH394 signals a received datagram (INT# low), at most
                // 2 ms for the housekeeping. Yield once first: with INT# held low (a datagram
                // left unread on purpose) the wait returns at once, and the other tasks (the
                // watchdog among them) must still run.
                // Never sleep with data in a buffer, whatever the chip does with INT#: a pass reads
                // at most two datagrams per socket and clears RECV on the first, and the chip may
                // raise RECV (and INT#) only for a new arrival (emulator model; CH394DS1 is
                // silent). So every socket's Sn_RX_RS is checked first; data left means another
                // pass at once.
                embassy_futures::yield_now().await;
                if chip.rx_pending(0xFF).map_or(true, |m| m == 0) {
                    // Sleep until INT# or the next due deadline: 2 ms while P2 needs its tick
                    // (a session's 50 ms status packet and its timers); else the DHCP client's
                    // next step, the trial's limit or the update abandonment (0073 point 2), at most
                    // IDLE_MAX_MS (link check, trial confirmation; IP conflict and port unreachable also
                    // raise INT#).
                    // WFE in between.
                    let now = crate::now_ms();
                    let due = if p2.needs_tick() {
                        now + g7250_radio::ddc::TICK_MS
                    } else {
                        let mut d = dhcpc.as_ref().map_or(u64::MAX, |d| d.next_due());
                        if crate::update::trial_pending() {
                            d = d.min(g7250_update::trial::LIMIT_MS);
                        }
                        if let Some(a) = mgmt.update.stager.abandon_due() {
                            d = d.min(a);
                        }
                        d.clamp(now + 1, now + IDLE_MAX_MS)
                    };
                    // Regular sensor reads (0090; A3.9a item 6): a pass, and so a reading, every
                    // read period when they apply, session or not.
                    let due = if p2.sensors_regular() { due.min(now + g7250_radio::telemetry::pending::SENSOR_READ_MS) } else { due };
                    // A waiting Set IP store write (0121).
                    let due = set_ip_writes.due_at().map_or(due, |t| due.min(t.max(now + 1)));
                    // A commanded reset waiting for RF gone: a pass every ms (A1.9 step 2).
                    let due = if reset_wait.is_some() { due.min(now + 1) } else { due };
                    // The status packet's due time, in µs (every 1 ms keyed, every 50 ms otherwise),
                    // so that the pass that sends it comes then and not at the next 2 ms tick
                    // (B9.4; T-B9-01; emu on 736638d5 keyed, ek23 on b95e09d2 unkeyed).
                    let wake = embassy_time::Instant::from_millis(due);
                    let wake = p2.status_due_us().map_or(wake, |t| wake.min(embassy_time::Instant::from_micros(t)));
                    // A key under way: wake when its settle ends, so the key lands at that pass
                    // (fw-m2's K2; B10.5's key latency). And, both through sleep_bound, a pending
                    // unkey's RF-gone time still to come: the pass then runs the safety
                    // tick (P2::safety_tick_due), so RF gone is judged at t_rf_off (T-A3-76). The
                    // keyed timeout's own time, the tick's other due time, needs no wake here:
                    // keyed, the status packet above wakes the task every 1 ms (2 ms beside a
                    // DUC stream, whose 1029 datagrams come every 1.25 ms), so the timeout is
                    // judged within that of its time (its wake here cost 480 bytes of flash).
                    let wake = sleep_bound(p2, wake);
                    // A DDC0 packet's worth waits (the slot's cap held it back): no sleep, the
                    // next pass at once, after socket 7 above (ddc::Ddc0::backlog).
                    let wake = if p2.ddc0_backlog() { crate::now() } else { wake };
                    crate::wakes::net_sleep();
                    // As before the sleep above (fw-m2's D1), and the held datagram (item 3).
                    let _ = chip.complete();
                    duc_flush(&mut chip, p2, &mut held, &mut steps);
                    let _ = embassy_futures::select::select3(int.wait_for_low(), Timer::at(wake), crate::fault::WAKE.wait()).await;
                    let woke = crate::now();
                    // An arrival on 1027 would have ended this sleep (INT#): it is no stretch
                    // without a read (0054).
                    p2.hp_gap.restart(woke.as_micros(), p2.session.running());
                }
            }
            Err(e) => {
                // Stuck (a flood of short frames on 1024 keeps RX_RSR moving): 1 ms, inside the
                // ring, and the next pass reads again; a bus failure: 100 ms (fw-m2's H2).
                let ms = e.recv_pause_ms();
                if ms >= g7250_ch394::RECV_FAULT_PAUSE_MS {
                    println!("net: receive error {:?}", e);
                }
                // Ended at a pending unkey's RF-gone time: the next pass's top ticks (T-A3-76 on
                // 987f7d80).
                Timer::at(sleep_bound(p2, crate::now() + Duration::from_millis(ms))).await;
            }
        }
    }
}
