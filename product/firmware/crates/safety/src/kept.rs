// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The block of RAM kept over a reset that holds the counters and the boot stage's handover
//! (the board's persist.rs, which places it and reads it with bus faults ignored): what is taken
//! from it and what is written to it, for host tests with words that cannot be read.
//!
//! [`WORDS`] 64-bit words: two counter slots of [`SLOT_WORDS`], three of the handover, then the
//! commanded-reset word (A1.7, A3.6 "Evidence at the next start"; 0078).

use crate::counters::{Counters, SLOT_WORDS};
use crate::logring::Words;
use crate::reset::Flags;

/// The first word of the handover.
pub const HANDOVER: usize = 2 * SLOT_WORDS;
/// The commanded-reset word (0078 point 1).
pub const COMMANDED: usize = HANDOVER + 3;
pub const WORDS: usize = COMMANDED + 1;

/// Where the board places the block: section `.persist` (board/common/src/persist.rs) in the
/// `PERSIST` region of the boot stage's and both slots' memory.x; check-kept-ram.py checks the
/// symbol in every ELF. The host test below holds these to those files.
pub const BASE: u32 = 0x2401_FF80;
pub const LEN: u32 = 128;
const _: () = assert!(WORDS * 8 <= LEN as usize);
/// The commanded-reset word's address and size (one whole 64-bit word).
pub const COMMANDED_ADDR: u32 = BASE + COMMANDED as u32 * 8;
pub const COMMANDED_SIZE: u32 = 8;

/// The `[kept_ram]` part of the store map (build.sh's `g7250-store-map.txt`), for the emulator's
/// fixtures (T-A3-62); the radio never reads it.
pub fn write_map(w: &mut impl core::fmt::Write) -> core::fmt::Result {
    writeln!(w, "[kept_ram]")?;
    writeln!(w, "# RAM kept over a reset without power loss (A3.5, A3.6; 0078), written in whole aligned 64-bit words (ECC).")?;
    writeln!(w, "persist = 0x{:08X}-0x{:08X}", BASE, BASE + LEN)?;
    writeln!(w, "reset_word = 0x{:08X}  (the commanded-reset word, A1.7, A3.6; 0078)", COMMANDED_ADDR)?;
    writeln!(
        w,
        "reset_word_size = {}  bytes (u64: low u32 the reason line's sequence number, high u32 !(sequence ^ 0x{:08X}); 0 = cleared)",
        COMMANDED_SIZE, COMMANDED_MIX
    )
}

/// The commanded-reset word holds the reason line's sequence number in its low half and that
/// number, inverted and mixed with this, in its high half: 0 (the cleared state) and a half
/// written word do not check; power-on content of the RAM is not read (power loss), and an ECC
/// error on a read fails it too ([`Words::get`] gives `None`).
const COMMANDED_MIX: u32 = 0x4737_434D; // "G7CM"

fn commanded(seq: u32) -> u64 {
    seq as u64 | ((!(seq ^ COMMANDED_MIX)) as u64) << 32
}

/// The last write before a commanded reset, after the reason line `seq` (A1.7; 0078). The
/// caller makes sure it has reached the RAM (a barrier; the kept RAM is not cached).
pub fn set_commanded(m: &mut impl Words, seq: u32) {
    m.set(COMMANDED, commanded(seq));
}

/// Clear the word: one write of a whole word, no read (the fault handler; the boot stage at
/// every start).
pub fn clear_commanded(m: &mut impl Words) {
    m.set(COMMANDED, 0);
}

/// The sequence number a valid word names.
pub fn read_commanded(m: &impl Words) -> Option<u32> {
    let w = m.get(COMMANDED)?;
    (w == commanded(w as u32)).then_some(w as u32)
}

/// One of the reason lines A1.7 lists for a commanded reset (A1.7 "The reason before a commanded
/// reset"; A3.6 "Evidence at the next start").
pub fn is_reason_line(text: &[u8]) -> bool {
    const WHOLE: [&[u8]; 5] = [b"restart: restart", b"restart: factory-reset", b"restart: update-abandoned", b"restart: installer-abandoned", b"restart: trial-unconfirmed"];
    const PREFIX: [&[u8]; 2] = [b"restart: update-activated slot ", b"rollback commanded: slot "];
    WHOLE.contains(&text) || PREFIX.iter().any(|p| text.len() > p.len() && text.starts_with(p))
}

/// The stop code of A3.6 "Stall while keyed" (0147 (b)).
pub const KEYED_STALL_STOP: &str = "keyed-stall";

/// Whether `text` is the backstop's stop line, `restart: stop keyed-stall` (0147 (b)): the start
/// after it raises INTERNAL_ERROR `keyed-stall` (class 2) instead of WDT_RESET_AT_START.
pub fn is_keyed_stall(text: &[u8]) -> bool {
    text == b"restart: stop keyed-stall"
}

/// The kind in the line `restart: processor fault <kind>` (0075 point 2): the vector (3 HardFault,
/// 4 MemManage, 5 BusFault, 6 UsageFault), or for a HardFault escalated from another fault (HFSR
/// FORCED, bit 30) the fault status that is set (CFSR: MMFSR [7:0], BFSR [15:8], UFSR [31:16];
/// ARMv7-M), in that order; a HardFault of its own (FORCED or VECTTBL, bit 1) is "hard".
pub const fn fault_kind(vector: u32, hfsr: u32, cfsr: u32) -> &'static str {
    let forced = hfsr & 1 << 30 != 0;
    match vector {
        4 => "memmanage",
        5 => "bus",
        6 => "usage",
        3 if forced && cfsr & 0xFF != 0 => "memmanage",
        3 if forced && cfsr & 0xFF00 != 0 => "bus",
        3 if forced && cfsr & 0xFFFF_0000 != 0 => "usage",
        3 if hfsr & (1 << 30 | 1 << 1) != 0 => "hard",
        _ => "other",
    }
}

/// The evidence at a start (A3.6 "Evidence at the next start"; 0075 point 4, 0078 point 1):
/// a start whose flags name a software reset is a commanded reset only if the word read was
/// valid, names the last entry kept, and that entry is a reason line; else an unexpected stop.
/// `last` is the last entry kept (its sequence number and text), `None` with the log lost or
/// empty. Power loss and every other cause are never an unexpected stop.
pub fn unexpected_stop(flags: Flags, word: Option<u32>, last: Option<(u32, &[u8])>) -> bool {
    if flags.power_lost() || flags.cause() != crate::reset::Cause::Software {
        return false;
    }
    !matches!((word, last), (Some(w), Some((seq, text))) if w == seq && is_reason_line(text))
}

/// The console line after `start: unexpected stop`: the last entry kept, the one that made the
/// start an unexpected stop (a `restart: processor fault <kind>` or `restart: stop <code>` line,
/// another line, or none), so the console shows the cause (A3.6 "Evidence at the next start").
/// Only on the console: the entry is in the ring already. The entry is (sequence number, uptime
/// in ms, text), `None` with the log lost or empty; a byte outside printable ASCII shows as `?`.
pub struct LastKept<'a>(pub Option<(u32, u32, &'a [u8])>);

impl core::fmt::Display for LastKept<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        use core::fmt::Write as _;
        let Some((seq, up, text)) = self.0 else {
            return f.write_str("start: last entry kept: none (log lost or empty)");
        };
        write!(f, "start: last entry kept: #{seq} at {up} ms: ")?;
        for &b in text {
            f.write_char(if (0x20..0x7F).contains(&b) { b as char } else { '?' })?;
        }
        Ok(())
    }
}

const HANDOVER_MAGIC: u32 = 0x4737_4842; // "G7HB"

/// What the boot stage's TX path check found (A3.6b; 0066 addendum), and the reset flags of this
/// start: written by the boot stage just before the jump, taken and cleared by the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handover {
    /// Microseconds from the boot stage's start to its first check.
    pub first_check_us: u32,
    /// A fault it found: index into the Table A3-6 pins, bit 7 the configuration (else the level).
    pub fault: Option<u8>,
    /// A mismatch run still open at the jump: pin index and its start, ms since the boot stage
    /// start (the DWT cycle counter runs on into the application).
    pub open: Option<(u8, u32)>,
    /// The reset flags of this start, read once by the boot stage (0068).
    pub reset: Flags,
    /// The boot stage judged this start an unexpected stop (0075 point 4; 0078).
    pub unexpected_stop: bool,
}

/// The boot stage, just before the jump; the magic word last.
pub fn write_handover(m: &mut impl Words, h: &Handover) {
    let f = h.fault.unwrap_or(0xFF) as u64;
    let (oi, os) = h.open.map_or((0xFFu64, 0u64), |(i, s)| (i as u64, s as u64));
    let r = h.reset.bits() as u32 | (h.unexpected_stop as u32) << 8;
    m.set(HANDOVER + 2, r as u64 | (!r as u64) << 32);
    m.set(HANDOVER + 1, f | oi << 8 | os << 32);
    m.set(HANDOVER, HANDOVER_MAGIC as u64 | (h.first_check_us as u64) << 32);
}

/// The application, at start: the boot stage's handover of this start, then cleared. `None` if
/// there is none or any word of it cannot be read.
pub fn take_handover(m: &mut impl Words) -> Option<Handover> {
    let words = (m.get(HANDOVER), m.get(HANDOVER + 1), m.get(HANDOVER + 2));
    m.set(HANDOVER, 0);
    let (Some(w0), Some(w1), Some(w2)) = words else { return None };
    if w0 as u32 != HANDOVER_MAGIC || w2 as u32 != !((w2 >> 32) as u32) {
        return None;
    }
    let b = |v: u64| (v != 0xFF).then_some(v as u8);
    Some(Handover {
        first_check_us: (w0 >> 32) as u32,
        fault: b(w1 & 0xFF),
        open: b((w1 >> 8) & 0xFF).map(|i| (i, (w1 >> 32) as u32)),
        reset: Flags::from_bits(w2 as u8),
        unexpected_stop: w2 & 0x100 != 0,
    })
}

fn read(m: &impl Words, slot: usize) -> [u64; SLOT_WORDS] {
    let mut w = [0u64; SLOT_WORDS];
    for (k, x) in w.iter_mut().enumerate() {
        // A word that cannot be read makes the slot fail: zeros do not check.
        match m.get(slot * SLOT_WORDS + k) {
            Some(v) => *x = v,
            None => return [0; SLOT_WORDS],
        }
    }
    w
}

/// Values and check first, the header (magic, sequence) last: a reset in between leaves this slot
/// invalid and the other one is used.
fn write(m: &mut impl Words, slot: usize, w: &[u64; SLOT_WORDS]) {
    for k in (0..SLOT_WORDS).rev() {
        m.set(slot * SLOT_WORDS + k, w[k]);
    }
}

fn newest(m: &impl Words) -> Option<(usize, u32, Counters)> {
    Counters::newest(&read(m, 0), &read(m, 1))
}

/// At start, before any other use: `power_lost` from the reset flags (power-on or brown-out; the
/// block is then written and not read). Returns the counters kept over the reset, and whether they
/// were found (false: they start again at 0).
pub fn start(m: &mut impl Words, power_lost: bool) -> (Counters, bool) {
    if !power_lost && let Some((_, _, c)) = newest(m) {
        return (c, true);
    }
    let z = Counters::default();
    write(m, 0, &z.encode(0));
    write(m, 1, &z.encode(0));
    (z, false)
}

/// The counters kept (zero if none; after [`start`] there always are some).
pub fn get(m: &impl Words) -> Counters {
    newest(m).map_or(Counters::default(), |n| n.2)
}

/// The unexpected-stop path (A3.6; 0075, 0078) entered once per run: a second entry (a fault or a
/// panic inside the first one's log write) resets at once, with no log line, instead of logging
/// again. Without it the path can recurse (finish, the log write, a panic, stop, finish ...)
/// until the stack leaves RAM and the core locks up, which ends only by the watchdog.
pub struct StopGuard(core::sync::atomic::AtomicBool);

impl Default for StopGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl StopGuard {
    pub const fn new() -> Self {
        StopGuard(core::sync::atomic::AtomicBool::new(false))
    }

    /// The path is entered: true the first time in this run (log, then reset), false after that
    /// (reset now). Only stores, so it is safe at any priority.
    pub fn first(&self) -> bool {
        use core::sync::atomic::Ordering::SeqCst;
        if self.0.load(SeqCst) {
            return false;
        }
        self.0.store(true, SeqCst);
        true
    }
}

/// The newest counter slot as this run last read or wrote it (A3.5 "Counters"), so that after the
/// start the block is not read again. The board reads kept RAM with tolerant reads under
/// FAULTMASK, where a processor fault cannot be taken: the core locks up until the watchdog
/// (0075 point 5; T-A3-62 on 5223767). After [`Newest::start`] every word of the counter slots
/// was written in this power cycle by this firmware, which knows what it wrote, so a read would
/// learn nothing. [`Newest::set`] writes the same words as [`set`] would, without its reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Newest(Option<(usize, u32, Counters)>);

impl Newest {
    /// At start, before any other use, as [`start`]: the only reads of the counter slots. Returns
    /// the cache and whether counters were found.
    pub fn start(m: &mut impl Words, power_lost: bool) -> (Self, bool) {
        let (_, found) = start(m, power_lost);
        (Newest(newest(m)), found)
    }

    /// The counters kept, as [`get`] would read them.
    pub fn counters(&self) -> Counters {
        self.0.map_or(Counters::default(), |n| n.2)
    }

    /// Keep new counters, as [`set`]: the slot that is not the newest, the next sequence number;
    /// nothing written if unchanged. No read.
    pub fn set(&mut self, m: &mut impl Words, c: &Counters) {
        let (i, seq) = match self.0 {
            Some((_, _, old)) if old == *c => return,
            Some((i, s, _)) => (1 - i, s.wrapping_add(1)),
            None => (0, 1),
        };
        write(m, i, &c.encode(seq));
        self.0 = Some((i, seq, *c));
    }
}

/// Keep new counters, in the slot that is not the newest valid one.
pub fn set(m: &mut impl Words, c: &Counters) {
    let (i, seq) = match newest(m) {
        Some((_, _, old)) if old == *c => return,
        Some((i, s, _)) => (1 - i, s.wrapping_add(1)),
        None => (0, 1),
    };
    write(m, i, &c.encode(seq));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    // The host tests of the radio-target M3 tests (PLAN 23), with these helpers: kept/tests/radio.rs.
    mod radio;

    /// The block with words that cannot be read (a whole write makes a word good again, as the
    /// ECC is written with it); every read is counted, the words written are kept in order.
    #[derive(Clone)]
    struct Ram {
        w: [u64; WORDS],
        bad: [bool; WORDS],
        reads: Cell<u32>,
        writes: Vec<usize>,
    }

    impl Words for Ram {
        fn get(&self, i: usize) -> Option<u64> {
            self.reads.set(self.reads.get() + 1);
            (!self.bad[i]).then_some(self.w[i])
        }
        fn set(&mut self, i: usize, v: u64) {
            self.w[i] = v;
            self.bad[i] = false;
            self.writes.push(i);
        }
    }

    const NEW: Counters = Counters { trip_count: 5, entries: [1, 2, 0], resets: [0, 3, 1, 0, 0] };
    const OLD: Counters = Counters { trip_count: 4, ..NEW };

    /// Slot `newer` holds NEW, the other OLD; a handover is there.
    fn ram(newer: usize) -> Ram {
        let mut m = Ram { w: [0; WORDS], bad: [false; WORDS], reads: Cell::new(0), writes: vec![] };
        write(&mut m, 1 - newer, &OLD.encode(8));
        write(&mut m, newer, &NEW.encode(9));
        write_handover(&mut m, &handover());
        m.writes.clear();
        m
    }

    fn handover() -> Handover {
        Handover { first_check_us: 17, fault: Some(0x83), open: Some((2, 41)), reset: Flags { software: true, pin: true, ..Flags::default() }, unexpected_stop: true }
    }

    #[test]
    fn the_stop_path_logs_on_its_first_entry_only() {
        // A fault or a panic inside the path's own log write enters it again: that entry resets
        // at once, so the path cannot recurse until the stack leaves RAM (a lockup).
        let g = StopGuard::new();
        assert!(g.first(), "the first entry logs, then resets");
        for _ in 0..3 {
            assert!(!g.first(), "every later entry resets at once");
        }
        static G: StopGuard = StopGuard::new();
        assert!(G.first() && !G.first(), "usable as a static, from any context");
    }

    #[test]
    fn the_cached_counters_read_nothing_after_start_and_write_what_set_writes() {
        // T-A3-62 on 5223767: a fault raised inside a tolerant read (FAULTMASK) locks the core
        // up. After the start, Newest reads no kept word, and writes word for word what kept::set
        // writes, so the next start (kept::get reading the block) sees the same counters.
        let steps = [NEW, Counters { trip_count: 6, ..NEW }, Counters { trip_count: 6, ..NEW }, Counters { entries: [2, 2, 0], ..NEW }, OLD];
        for power_lost in [false, true] {
            for newer in [0, 1] {
                let (mut a, mut b) = (ram(newer), ram(newer));
                let (_, fa) = start(&mut a, power_lost);
                let (mut n, fb) = Newest::start(&mut b, power_lost);
                assert_eq!(fa, fb);
                assert_eq!(n.counters(), get(&a));
                let reads = b.reads.get();
                for c in &steps {
                    set(&mut a, c);
                    n.set(&mut b, c);
                    assert_eq!(n.counters(), *c);
                    assert_eq!(a.w, b.w, "the same words, power lost {power_lost}, newer {newer}, {c:?}");
                }
                assert_eq!(b.reads.get(), reads, "no read after the start");
                assert_eq!(get(&b), OLD, "the next start reads what the cache kept");
            }
        }
    }

    /// One start as the application does it (main.rs, fault.rs): the counters from the kept block,
    /// this reset counted, then `WDT_RESET_AT_START` entered and counted if the start calls for
    /// it. Returns the cache, whether counters were kept, and the fault latch of the run.
    fn one_start(m: &mut Ram, flags: Flags, unexpected_stop: bool) -> (Newest, bool, crate::fault::Faults) {
        use crate::fault::code::WDT_RESET_AT_START;
        let (mut n, kept) = Newest::start(m, flags.power_lost());
        if let Some(rc) = flags.counted() {
            let mut c = n.counters();
            c.count_reset(rc);
            n.set(m, &c);
        }
        let mut f = crate::fault::Faults::new();
        if flags.wdt_reset_at_start(unexpected_stop) {
            let mut c = n.counters();
            let k = c.count_entry(WDT_RESET_AT_START).unwrap();
            n.set(m, &c);
            f.raise_counted(WDT_RESET_AT_START, 0, k);
        }
        (n, kept, f)
    }

    #[test]
    fn watchdog_starts_are_counted_over_resets_and_the_third_is_class_2_t_a3_15_t_a3_38() {
        // T-A3-15, T-A3-38, T-A3-60 (P-SYS-9 aside): the counters over a run of starts through one
        // kept block, as the board does them. RAM at power-on cannot be read (its ECC was never
        // written): the start writes it without a read.
        use crate::counters::ResetCause::{IndependentWatchdog, Software, WindowWatchdog};
        let wdt = Flags { independent_watchdog: true, pin: true, ..Flags::default() };
        let wwdg = Flags { window_watchdog: true, pin: true, ..Flags::default() };
        let restart = Flags { software: true, pin: true, ..Flags::default() };
        let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
        let mut m = Ram { w: [0x5A5A_5A5A_5A5A_5A5A; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
        let entries = |n: &Newest| n.counters().entries[2];
        let resets = |n: &Newest, c: crate::counters::ResetCause| n.counters().resets[c as usize];

        let (n, kept, f) = one_start(&mut m, power_on, false);
        assert_eq!((kept, n.counters(), f.class()), (false, Counters::default(), 0), "power-on: from 0, no fault");
        // Both slots written before the cache reads them back: no unreadable word is read.
        assert_eq!((m.reads.get(), &m.writes[..2 * SLOT_WORDS]), (2 * SLOT_WORDS as u32, &[5, 4, 3, 2, 1, 0, 11, 10, 9, 8, 7, 6][..]), "unreadable RAM at power-on is written, then read");

        let (n, kept, f) = one_start(&mut m, wdt, false);
        assert_eq!((kept, entries(&n), resets(&n, IndependentWatchdog), f.class(), f.first_code()), (true, 1, 1, 1, 17));
        let (n, _, f) = one_start(&mut m, restart, false);
        assert_eq!((entries(&n), resets(&n, Software), f.class()), (1, 1, 0), "a RESTART keeps the counts and enters nothing");
        let (n, _, f) = one_start(&mut m, wwdg, false);
        assert_eq!((entries(&n), resets(&n, WindowWatchdog), f.class(), f.is_escalated(17)), (2, 1, 1, false), "the second: class 1");
        // The third since power-on: a software start the boot stage judged an unexpected stop.
        let (n, _, f) = one_start(&mut m, restart, true);
        assert_eq!((entries(&n), resets(&n, Software), f.class(), f.is_escalated(17)), (3, 2, 2, true), "the third: class 2 (A3.5 \"Escalation\")");
        let (n, _, f) = one_start(&mut m, wdt, false);
        assert_eq!((entries(&n), resets(&n, IndependentWatchdog), f.class()), (4, 2, 2), "and every later one");

        // A power loss starts the counts again, even with a watchdog flag beside it.
        let (n, kept, f) = one_start(&mut m, Flags { brown_out: true, ..wdt }, false);
        assert_eq!((kept, entries(&n), f.class()), (false, 1, 1));
        assert_eq!(n.counters().resets, [0, 0, 1, 0, 0], "from 0, then this start counted under the cause named");
        let (n, kept, f) = one_start(&mut m, wdt, false);
        assert_eq!((kept, entries(&n), resets(&n, IndependentWatchdog), f.class()), (true, 2, 2, 1), "counted again from there");
    }

    #[test]
    fn the_counters_over_the_starts_of_an_update_activation_trial_hang_crash_and_power_cut_a1_8() {
        // Item 6 (the update path under power loss), the kept block's half; the store's half is
        // in g7250-update's tests. An activation restarts commanded: no unexpected stop, the
        // counters kept. A trial that hangs (watchdog) or crashes (fault line, the word cleared)
        // enters WDT_RESET_AT_START, counted. A power cut in the trial starts the counts again
        // and is no unexpected stop.
        use crate::fault::code::WDT_RESET_AT_START;
        let sw = Flags { software: true, pin: true, ..Flags::default() };
        let wdt = Flags { independent_watchdog: true, pin: true, ..Flags::default() };
        let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
        let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
        // The start as the boot stage judges it (the word, the last entry kept), then the
        // application's start; the boot stage clears the word at every start.
        let start = |m: &mut Ram, flags: Flags, last: Option<(u32, &[u8])>| {
            let stop = unexpected_stop(flags, read_commanded(m), last);
            clear_commanded(m);
            (stop, one_start(m, flags, stop))
        };
        let (_, (n, _, _)) = start(&mut m, power_on, None);
        let mut c = n.counters();
        c.trip_count = 3;
        let mut n = n;
        n.set(&mut m, &c);

        // The activation: its reason line, then the word, then a software reset.
        let line: &[u8] = b"restart: update-activated slot B";
        assert!(is_reason_line(line));
        set_commanded(&mut m, 40);
        let (stop, (n, kept, f)) = start(&mut m, sw, Some((40, line)));
        assert!(!stop && kept && f.class() == 0, "a commanded restart: no unexpected stop, nothing entered");
        assert_eq!((n.counters().trip_count, n.counters().resets[1], n.counters().entries[2]), (3, 1, 0), "the counters kept, the reset counted");

        // The trial hangs: the watchdog resets it.
        let (_, (n, kept, f)) = start(&mut m, wdt, Some((41, b"start after software: log kept")));
        assert!(kept && f.first_code() == WDT_RESET_AT_START as u32);
        assert_eq!((n.counters().trip_count, n.counters().entries[2]), (3, 1));

        // The trial crashes: the fault path clears the word, logs, resets by software.
        set_commanded(&mut m, 42);
        clear_commanded(&mut m);
        let (stop, (n, _, f)) = start(&mut m, sw, Some((43, b"restart: processor fault bus")));
        assert!(stop && f.first_code() == WDT_RESET_AT_START as u32, "the crash is an unexpected stop");
        assert_eq!((n.counters().trip_count, n.counters().entries[2]), (3, 2));
        // A word left from an older reason line does not hide it either.
        set_commanded(&mut m, 40);
        let (stop, (n, _, _)) = start(&mut m, sw, Some((44, b"restart: processor fault hard")));
        assert!(stop);
        assert_eq!(n.counters().entries[2], 3, "the third since power-on");

        // A power cut in the trial: the counts start again; no unexpected stop is judged.
        set_commanded(&mut m, 45);
        let (stop, (n, kept, f)) = start(&mut m, power_on, Some((45, line)));
        assert!(!stop && !kept && f.class() == 0);
        assert_eq!(n.counters(), Counters::default());
        assert_eq!(read_commanded(&m), None, "the boot stage cleared the word");
    }

    #[test]
    fn the_cache_writes_a_slot_without_any_readable_one_and_across_the_sequence_wrap() {
        // No readable slot after the start (both unreadable, the start's own writes cut): the
        // cache writes slot 0 with sequence 1, as kept::set does, and the next start finds it.
        let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
        let mut n = Newest(None);
        n.set(&mut m, &NEW);
        assert_eq!(newest(&m), Some((0, 1, NEW)));
        // The sequence number wraps: the slot written after u32::MAX is still the newest.
        let mut m = ram(0);
        write(&mut m, 0, &OLD.encode(u32::MAX));
        write(&mut m, 1, &OLD.encode(u32::MAX - 1));
        let (mut n, found) = Newest::start(&mut m, false);
        assert!(found);
        n.set(&mut m, &NEW);
        assert_eq!(newest(&m), Some((1, 0, NEW)), "sequence 0 after u32::MAX is newer");
        let c = Counters { trip_count: 9, ..NEW };
        n.set(&mut m, &c);
        assert_eq!((newest(&m), n.counters()), (Some((0, 1, c)), c));
        assert_eq!(start(&mut m, false), (c, true), "the next start reads what the cache wrote");
    }

    #[test]
    fn the_kind_of_a_processor_fault_line_0075() {
        // 0075 point 2: the vector names the kind; an escalated HardFault (FORCED) names the fault
        // status set, MMFSR before BFSR before UFSR; VECTTBL or FORCED alone is "hard".
        const FORCED: u32 = 1 << 30;
        const VECTTBL: u32 = 1 << 1;
        for (hfsr, cfsr) in [(0, 0), (FORCED, 0xFFFF_FFFF), (VECTTBL, 0x100)] {
            assert_eq!([4, 5, 6].map(|v| fault_kind(v, hfsr, cfsr)), ["memmanage", "bus", "usage"], "the vector alone, {hfsr:#x} {cfsr:#x}");
        }
        let hard = |h, c| fault_kind(3, h, c);
        assert_eq!([hard(FORCED, 0x82), hard(FORCED, 0x8200), hard(FORCED, 0x0001_0000), hard(FORCED, 0x0200_0000)], ["memmanage", "bus", "usage", "usage"]);
        assert_eq!([hard(FORCED, 0x0101_0101), hard(FORCED, 0x0101_0100)], ["memmanage", "bus"], "MMFSR, then BFSR, then UFSR");
        assert_eq!([hard(FORCED, 0), hard(VECTTBL, 0), hard(VECTTBL, 0x8200), hard(FORCED | VECTTBL, 0)], ["hard"; 4]);
        assert_eq!([hard(0, 0), hard(0, 0x8200), hard(1 << 31, 0)], ["other"; 3], "no HardFault cause bit");
        assert_eq!([0, 1, 2, 7, 11, 15, 16].map(|v| fault_kind(v, FORCED, 0xFF)), ["other"; 7], "not a fault vector");
        // Every line of the path is an unexpected stop at the next start, never a reason line.
        for k in ["memmanage", "bus", "usage", "hard", "other"] {
            let line = std::format!("restart: processor fault {k}");
            assert!(line.len() <= "restart: processor fault memmanage".len());
            assert!(!is_reason_line(line.as_bytes()), "{line}");
            let sw = Flags { software: true, pin: true, ..Flags::default() };
            assert!(unexpected_stop(sw, Some(7), Some((7, line.as_bytes()))), "{line}");
        }
    }

    #[test]
    fn the_commanded_reset_word_0078() {
        let mut m = ram(0);
        assert_eq!(read_commanded(&m), None, "the cleared state does not check");
        set_commanded(&mut m, 41);
        assert_eq!(read_commanded(&m), Some(41));
        for seq in [0, 1, u32::MAX] {
            set_commanded(&mut m, seq);
            assert_eq!(read_commanded(&m), Some(seq));
        }
        // Half written, or one bit off: no.
        for w in [commanded(41) & 0xFFFF_FFFF, commanded(41) & !0xFFFF_FFFF, commanded(41) ^ 1 << 40, commanded(41) ^ 1, u64::MAX] {
            m.w[COMMANDED] = w;
            assert_eq!(read_commanded(&m), None, "{w:#x}");
        }
        // Unreadable: no. Cleared by one write and no read.
        set_commanded(&mut m, 41);
        m.bad[COMMANDED] = true;
        assert_eq!(read_commanded(&m), None);
        let (r, w) = (m.reads.get(), m.writes.len());
        clear_commanded(&mut m);
        assert_eq!((m.reads.get() - r, m.writes.len() - w, read_commanded(&m)), (0, 1, None));
        // The word is the last of the block, apart from the counters and the handover.
        assert_eq!((COMMANDED, WORDS), (HANDOVER + 3, 16));
    }

    #[test]
    fn a_cut_write_of_the_commanded_word_reads_as_the_old_value_the_new_one_or_none_t_a3_62() {
        // T-A3-62's cut writes (emu ram.cut): the 64-bit write may be two 32-bit stores, and a
        // reset may land between them, either half first. Every such tear of a set (0 to the
        // word) and of a clear (the word to 0) reads as the value before, the value after, or
        // no commanded reset: never as another sequence number.
        let tears = |from: u64, to: u64| {
            let (lo, hi) = (0xFFFF_FFFFu64, !0xFFFF_FFFFu64);
            [from, (from & hi) | (to & lo), (to & hi) | (from & lo), to]
        };
        let mut m = ram(0);
        for seq in [0u32, 1, 41, 0x8000_0000, !COMMANDED_MIX, u32::MAX] {
            for (from, to, what) in [(0, commanded(seq), "set"), (commanded(seq), 0, "clear")] {
                let ok = [read_word(from), read_word(to)];
                for w in tears(from, to) {
                    m.w[COMMANDED] = w;
                    let r = read_commanded(&m);
                    assert!(r.is_none() || ok.contains(&r), "{what} of {seq}: torn {w:#x} reads {r:?}");
                }
            }
        }
        fn read_word(w: u64) -> Option<u32> {
            (w == commanded(w as u32)).then_some(w as u32)
        }
    }

    #[test]
    fn reason_lines_of_a1_7() {
        for t in ["restart: restart", "restart: factory-reset", "restart: update-abandoned", "restart: installer-abandoned", "restart: trial-unconfirmed", "restart: update-activated slot B 0.1.2", "rollback commanded: slot B 0.1.2 to slot A 0.1.1"] {
            assert!(is_reason_line(t.as_bytes()), "{t}");
        }
        for t in ["restart: processor fault hard", "restart: stop panic", "start after software: log kept", "start: unexpected stop", "restart: restart2", "restart: update-activated slot ", "", "restart:"] {
            assert!(!is_reason_line(t.as_bytes()), "{t}");
        }
    }

    #[test]
    fn an_unexpected_stop_shows_the_last_entry_kept_on_the_console() {
        let show = |e: Option<(u32, u32, &[u8])>| std::format!("{}", LastKept(e));
        assert_eq!(show(Some((41, 132, b"restart: processor fault bus"))), "start: last entry kept: #41 at 132 ms: restart: processor fault bus");
        assert_eq!(show(Some((7, 0, b"restart: stop panic"))), "start: last entry kept: #7 at 0 ms: restart: stop panic");
        assert_eq!(show(Some((3, 5, b"net: a\x00b\xffc\n"))), "start: last entry kept: #3 at 5 ms: net: a?b?c?");
        assert_eq!(show(Some((3, 5, b""))), "start: last entry kept: #3 at 5 ms: ");
        assert_eq!(show(None), "start: last entry kept: none (log lost or empty)");
    }

    #[test]
    fn evidence_at_the_next_start_0075_0078() {
        let sw = Flags { software: true, pin: true, ..Flags::default() };
        let reason: &[u8] = b"restart: restart";
        assert!(!unexpected_stop(sw, Some(7), Some((7, reason))), "commanded");
        assert!(unexpected_stop(sw, None, Some((7, reason))), "no valid word");
        assert!(unexpected_stop(sw, Some(6), Some((7, reason))), "a word that names another entry");
        assert!(unexpected_stop(sw, Some(7), Some((7, b"restart: processor fault bus"))), "no reason line");
        assert!(unexpected_stop(sw, Some(7), None), "log lost");
        // Power loss and the other causes: never.
        for f in [Flags { power_on: true, software: true, ..Flags::default() }, Flags { brown_out: true, software: true, ..Flags::default() }, Flags::default(), Flags { pin: true, ..Flags::default() }, Flags { independent_watchdog: true, software: true, ..Flags::default() }] {
            assert!(!unexpected_stop(f, None, None), "{f:?}");
        }
    }

    #[test]
    fn an_unreadable_word_costs_its_slot_only() {
        for newer in 0..2 {
            for k in 0..SLOT_WORDS {
                // In the older slot: nothing lost, and the next write repairs it.
                let mut m = ram(newer);
                m.bad[(1 - newer) * SLOT_WORDS + k] = true;
                assert_eq!(start(&mut m, false), (NEW, true), "older slot, word {k}");
                assert!(m.writes.is_empty(), "nothing is written when counters were found");
                let next = Counters { trip_count: 6, ..NEW };
                set(&mut m, &next);
                assert_eq!(get(&m), next);
                assert_eq!(m.bad, [false; WORDS], "the slot was written in whole");
                // In the newer slot: the older one, as it was; a new value goes over the bad slot.
                let mut m = ram(newer);
                m.bad[newer * SLOT_WORDS + k] = true;
                assert_eq!(start(&mut m, false), (OLD, true), "newer slot, word {k}");
                assert_eq!(get(&m), OLD);
                set(&mut m, &next);
                assert_eq!(get(&m), next);
                assert!(m.writes.iter().all(|&i| i / SLOT_WORDS == newer), "the only good slot is never written");
                assert_eq!(m.bad, [false; WORDS]);
            }
        }
    }

    #[test]
    fn unreadable_words_in_both_slots_start_again_at_zero() {
        for a in 0..SLOT_WORDS {
            for b in 0..SLOT_WORDS {
                let mut m = ram(1);
                m.bad[a] = true;
                m.bad[SLOT_WORDS + b] = true;
                assert_eq!(get(&m), Counters::default());
                assert_eq!(start(&mut m, false), (Counters::default(), false), "words {a}, {b}");
                assert_eq!(m.bad, [false; WORDS], "both slots written in whole");
                assert_eq!(start(&mut m, false), (Counters::default(), true), "readable from now on");
            }
        }
        // Every word of the block, as RAM never written since power-up: nothing but the defaults.
        let mut m = ram(0);
        m.bad = [true; WORDS];
        assert_eq!(take_handover(&mut m), None);
        assert_eq!(start(&mut m, false), (Counters::default(), false));
        assert_eq!(get(&m), Counters::default());
        set(&mut m, &NEW);
        assert_eq!(get(&m), NEW);
    }

    #[test]
    fn a_set_with_no_readable_slot_writes_one() {
        let mut m = ram(0);
        m.bad[0] = true;
        m.bad[SLOT_WORDS] = true;
        set(&mut m, &NEW);
        assert_eq!(get(&m), NEW);
    }

    #[test]
    fn after_a_power_loss_the_counters_are_written_and_not_read() {
        let mut m = ram(0);
        m.bad = [true; WORDS];
        assert_eq!(start(&mut m, true), (Counters::default(), false));
        assert_eq!(m.reads.get(), 0);
        assert!((0..HANDOVER).all(|i| !m.bad[i]), "every counter word written");
        let mut m = ram(0);
        assert_eq!(start(&mut m, true), (Counters::default(), false), "also when the words are whole");
        assert_eq!(get(&m), Counters::default());
    }

    #[test]
    fn the_header_is_written_last_and_a_cut_write_leaves_the_other_slot() {
        let mut m = ram(0);
        let next = Counters { trip_count: 6, ..NEW };
        set(&mut m, &next);
        assert_eq!(m.writes, [11, 10, 9, 8, 7, 6], "slot 1, header last");
        for cut in 0..SLOT_WORDS {
            let mut x = ram(0);
            for &i in &m.writes[..cut] {
                x.set(i, m.w[i]);
            }
            // The word being written at the reset may be left unreadable.
            assert_eq!(get(&x), NEW, "cut after {cut} words");
            x.bad[m.writes[cut]] = true;
            assert_eq!(start(&mut x, false), (NEW, true), "cut in word {cut}");
        }
    }

    #[test]
    fn the_handover_is_taken_once_and_not_with_an_unreadable_word() {
        let mut m = ram(0);
        assert_eq!(take_handover(&mut m), Some(handover()));
        assert_eq!(take_handover(&mut m), None, "taken once");
        for k in 0..3 {
            let mut m = ram(0);
            m.bad[HANDOVER + k] = true;
            assert_eq!(take_handover(&mut m), None, "word {k}");
            assert_eq!(m.writes, [HANDOVER], "cleared all the same");
            assert_eq!(take_handover(&mut m), None);
            assert_eq!(start(&mut m, false), (NEW, true), "the counters are not touched");
        }
        // Not whole: no magic, or the flags do not match their complement.
        for k in [0, 2] {
            let mut m = ram(0);
            m.w[HANDOVER + k] ^= 1;
            assert_eq!(take_handover(&mut m), None, "word {k} changed");
        }
        let none = Handover { fault: None, open: None, ..handover() };
        write_handover(&mut m, &none);
        assert_eq!(m.writes.last(), Some(&HANDOVER), "the magic word last");
        assert_eq!(take_handover(&mut m), Some(none));
    }
    #[test]
    fn the_map_s_reset_word_is_where_the_board_places_it_t_a3_62() {
        // The PERSIST region of the boot stage and both slots, and the ELF check, all name BASE and
        // LEN; the commanded-reset word is the block's last word.
        let region = format!("PERSIST : ORIGIN = 0x{:08X}, LENGTH = {}", BASE, LEN);
        for (name, x) in [
            ("boot/memory.x", include_str!("../../../board/boot/memory.x")),
            ("app/memory-slot-a.x", include_str!("../../../board/app/memory-slot-a.x")),
            ("app/memory-slot-b.x", include_str!("../../../board/app/memory-slot-b.x")),
        ] {
            assert!(x.contains(&region), "{name} lacks {region}");
        }
        let check = include_str!("../../../board/check-kept-ram.py");
        assert!(check.contains(&format!("\".persist\": (0x{:08X}, {})", BASE, LEN)), "check-kept-ram.py WANT");
        assert!(check.contains(&format!("\"persist6REGION\": 0x{:08X}", BASE)), "check-kept-ram.py SYMBOLS");
        assert_eq!(COMMANDED_ADDR, 0x2401_FFF8);
        assert_eq!(COMMANDED_ADDR + COMMANDED_SIZE, BASE + LEN, "the last word of the block");
        assert_eq!(COMMANDED_ADDR % 8, 0, "a whole aligned 64-bit word");

        let mut m = String::new();
        write_map(&mut m).unwrap();
        assert!(m.starts_with("[kept_ram]\n"), "{m}");
        for l in ["persist = 0x2401FF80-0x24020000", "reset_word = 0x2401FFF8  (", "reset_word_size = 8  bytes (", "^ 0x4737434D); 0 = cleared)"] {
            assert!(m.contains(l), "{l} in {m}");
        }

        // The word the map describes is the one set_commanded writes and read_commanded takes.
        let mut w = Ram { w: [0; WORDS], bad: [false; WORDS], reads: Cell::new(0), writes: vec![] };
        set_commanded(&mut w, 0x1234_5678);
        let v = w.get(COMMANDED).unwrap();
        assert_eq!(v as u32, 0x1234_5678);
        assert_eq!((v >> 32) as u32, !(0x1234_5678u32 ^ 0x4737_434D));
        assert_eq!(read_commanded(&w), Some(0x1234_5678));
        clear_commanded(&mut w);
        assert_eq!(w.get(COMMANDED), Some(0));
    }
}
