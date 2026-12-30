// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The give-up of the flash wait loop (board/common flash.rs `wait_and_lock`): an erase or a
//! program that does not end within 2 x t_erase_max has failed (B2.3 "flash work that fails";
//! 0065 point 2), and past that limit the loop no longer feeds the IWDG, so an operation that
//! never ends is the watchdog reset (0081 point 2).
//!
//! The loop measured its wait on the DWT cycle counter alone. With the counter stopped (the case
//! DL1 latches as INTERNAL_ERROR dl1-cycle-counter, spec 9686ae02) the difference stayed 0, the
//! give-up never came and the loop fed the IWDG at every poll: an operation that never ended hung
//! masked with nothing bounding it (gate 571 N2). The wait is now also counted in polls: each poll
//! takes at least [`MIN_POLL_CYCLES`], so `polls x MIN_POLL_CYCLES` never exceeds the cycles
//! really waited, and the larger of the two counts. With the counter running the cycles are the
//! larger (nothing changes); with it stopped the polls bound the wait, later than the limit by the
//! ratio of a real poll to [`MIN_POLL_CYCLES`], never earlier.
//!
//! `#[inline(always)]` arithmetic only: the loop runs from RAM with interrupts masked and must not
//! call into flash (board/check-ramfunc.sh).

/// The fewest core cycles one poll of the wait loop can take before the give-up: the IWDG key
/// write and its record (WdgGap::refreshed), two reads of CYCCNT, the poll count, the give-up
/// test, the pin sampler's test and the FLASH_SR1 read with its BSY test. In RAM, masked, the
/// sampler off: on b96e5127's images that shortest path is 39 instructions in both routines
/// (flash_erase_from_ram, flash_program_from_ram; boot stage and slots alike), 11 of them loads
/// and stores; the Cortex-M7 issues at most two a cycle, so at least 20 cycles. 16 is under that,
/// with room for a shorter build of the same loop; board/check-flash-poll.py checks every built
/// image against this constant (gate 596 N1), so a build whose loop got shorter fails.
///
/// The stopped counter's bound, then: the give-up after LIMIT_CYCLES / 16 + 1 polls (8 s at 64 MHz:
/// 32 000 001 polls). At the fastest poll that is 8 s x 39 / 32, about 10 s; at the emulator's
/// slowest pre-give-up poll so far, 43 instructions at one a cycle, 21.5 s; with the A3.6b sampler
/// on and every pin judged (about 360 instructions a poll, six pins of about 45 with four GPIO
/// reads each), about 180 s at one instruction a cycle, on the order of 250 s on the core with
/// the GPIO reads' wait states. After the give-up the IWDG is no longer fed: its reset 2 s later
/// if the operation never ends.
pub const MIN_POLL_CYCLES: u32 = 16;

/// The cycles waited: the cycle counter's difference `cycles`, or `polls` x [`MIN_POLL_CYCLES`]
/// if that is larger (a stopped or stalled counter).
#[inline(always)]
pub const fn waited(cycles: u32, polls: u32) -> u32 {
    let by_polls = polls.saturating_mul(MIN_POLL_CYCLES);
    if cycles > by_polls { cycles } else { by_polls }
}

/// Whether the wait is past `limit` cycles (`flash::LIMIT_CYCLES`): the give-up.
#[inline(always)]
pub const fn gave_up(cycles: u32, polls: u32, limit: u32) -> bool {
    waited(cycles, polls) > limit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2 x t_erase_max (8 s) at 64 MHz, as flash.rs's LIMIT_CYCLES.
    const LIMIT: u32 = 8_000 * 64_000;

    #[test]
    fn with_the_counter_running_the_give_up_is_the_counters_as_before() {
        // Every poll at least MIN_POLL_CYCLES: the cycles are never below polls x MIN, so the
        // decision is the counter's alone, at every poll cost from the minimum up.
        for per_poll in [MIN_POLL_CYCLES, 22, 43, 200, 5_000] {
            let mut polls = 0u32;
            let mut cycles = 0u32;
            while cycles <= LIMIT + 2 * per_poll {
                polls += 1;
                cycles += per_poll;
                assert_eq!(gave_up(cycles, polls, LIMIT), cycles > LIMIT, "{per_poll} cycles a poll, {polls} polls");
                assert_eq!(waited(cycles, polls), cycles);
                if cycles > LIMIT {
                    break;
                }
                // Skip ahead: the decision only changes near the limit.
                if cycles < LIMIT - 4 * per_poll {
                    let n = (LIMIT - 4 * per_poll - cycles) / per_poll;
                    polls += n;
                    cycles += n * per_poll;
                }
            }
        }
    }

    #[test]
    fn with_the_counter_stopped_the_polls_bound_the_wait() {
        // CYCCNT stopped: its difference stays 0 (or any value it froze at, below the limit).
        let polls_to_give_up = LIMIT / MIN_POLL_CYCLES + 1;
        for frozen in [0u32, 1, 12_345, LIMIT / 2] {
            assert!(!gave_up(frozen, polls_to_give_up - 1, LIMIT), "not before the limit's polls");
            assert!(gave_up(frozen, polls_to_give_up, LIMIT), "frozen at {frozen}: the polls give up");
        }
        // Gate 571 N2's case: before, `gave_up` was `cycles > LIMIT`, never true with the
        // counter's difference stuck at 0.
    }

    #[test]
    fn the_polls_never_give_up_before_the_limit_is_really_waited() {
        // A poll takes at least MIN_POLL_CYCLES, so when the polls give up the real wait is at
        // least the limit: polls x MIN > LIMIT implies polls x real >= polls x MIN > LIMIT.
        let polls = LIMIT / MIN_POLL_CYCLES + 1;
        assert!(polls as u64 * MIN_POLL_CYCLES as u64 > LIMIT as u64);
        assert!((polls - 1) as u64 * MIN_POLL_CYCLES as u64 <= LIMIT as u64);
        // And the bound is finite: at the slowest poll seen on the emulator (one instruction a
        // cycle, 43 a poll) the stopped counter's give-up comes at 8 s x 43 / 16, about 21.5 s.
        assert_eq!(polls as u64 * 43 / 64_000, 21_500);
    }

    #[test]
    fn the_poll_count_saturates_and_still_gives_up() {
        assert_eq!(waited(0, u32::MAX), u32::MAX);
        assert!(gave_up(0, u32::MAX, LIMIT));
        assert!(gave_up(u32::MAX, 0, LIMIT));
    }

    #[test]
    fn the_limit_and_the_poll_product_fit_u32() {
        const _: () = assert!((LIMIT / MIN_POLL_CYCLES + 1) as u64 * (MIN_POLL_CYCLES as u64) < u32::MAX as u64);
    }
}
