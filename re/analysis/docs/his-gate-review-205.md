# HIS gate review 205: fw/v2-m4 8a567a35..33e311f0 (wdg_gap_max_ms counts every IWDG refresh)

Requested by openg7250, 2026-12-21. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

8a567a35 is an ancestor of 33e311f0. There is one commit, no merges, and author and committer are
on8st.

### The tracker

The new module `g7250_safety::wdg_gap::WdgGap` keeps the last refresh and the longest gap, in
DWT cycles.
- The first refresh only starts the count.
- Gaps use a wrapping difference. The counter wraps after about 67 s at 64 MHz, far beyond the
  IWDG timeout, so every gap that does not end in a watchdog reset is exact.
- `max_ms` rounds up.
- Five host tests cover: no gap before two refreshes, the kept maximum, the wrap, rounding, and
  the erase case. In the erase case the new count gives 250 ms, against the old count's 8300 ms.

### Where refreshes are recorded

- **flash.rs, in RAM.** `static mut WDG_GAP` lives in .bss. `iwdg_refreshed` is
  `#[inline(always)]` and is called right after each of wait_and_lock's two `IWDG1_KR` writes.
  Interrupts are masked there and the code runs from RAM. check-ramfunc passes, so no branch
  leaves RAM.
- **main.rs.** `iwdg_refreshed_now()` runs inside `interrupt::free` and follows each of the three
  `wd.pet()` calls: at start, in the store-fill test build, and in the watchdog task.
- **Readers.** `wdg_gap_max_ms()` copies the tracker under the same mask.
  `update::watchdog_gap_max_ms` now returns that value.
- **The trial check is unchanged.** `WDG_PET_MS` is still set by the watchdog task only, and
  `watchdog_serviced` (0044) still reads it.
- **The cycle counter.** `cycle_counter_on()` moves ahead of `IndependentWatchdog::new`, before
  the first refresh. It is idempotent; the EXTI timing from review 201 reads the same counter.

### Output

- The pre-restart line (`RisenSteps`) ends with `wdg_gap_max_ms=N`. Its bound goes from 240 to
  270 bytes, about 24 ms at 115200 baud. That is still well inside T-A1-94's 100 ms, which the
  count measured at 1 and 2 ms with the shorter line.
- This is not a load-line field, so review 202 O1's 1500-byte bound is untouched.

### Definition

The field's definition belongs to the firmware: mgmt::Stats says "the longest time between two
refreshes of the MCU watchdog (IWDG) since start, ms". The spec does not define it. The commit
brings the code in line with that text, and mgmt.rs and wdg_gap.rs now say the same. This answers
what I said I would check under review 203's count item.

### Guard

forbidden.rs `every_iwdg_refresh_is_recorded_for_wdg_gap_max_ms` pins:
- each of flash.rs's two `IWDG1_KR` writes, followed at once by its record;
- four uses of `iwdg_refreshed`;
- the inline attribute and the masked `iwdg_refreshed_now`;
- three `wd.pet()` calls, each followed at once by its record;
- the cycle counter started before the first `IndependentWatchdog::new`;
- `WDG_GAP` and `IWDG1_KR` used only in flash.rs, and `.pet()` only in main.rs;
- `watchdog_gap_max_ms` reading flash.rs's tracker.

The B2.3 feed pin under `!gave_up` follows the new text. The feeding itself is unchanged: there is
no refresh past the give-up, as before.

## Hardware content

Nothing new:
- the IWDG reload key 0xAAAA and the DWT counter are public reference-manual and ARM facts;
- the 2 x t_erase_max limit and the 2000 ms IWDG timeout are the product's own, already cleared;
- no stock sequence, value or timing appears.

## Scans

- Token scan: EXTI15_10 in a moved comment; IWDG1_KR, 0xAAAA and DWT_CYCCNT in forbidden.rs pins
  of code that was already cleared; the DWT wrap figure in a comment. No withheld items.
- Commit-message scan: no hits.

## Test log

fw-m4's rgate-test-33e311f0.log:
- "test result: ok" x294, FAILED x0;
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0", ==COMMIT== 33e311f0.

## Observations

- O1 (nit): `wd.pet()` and its masked record are two steps. An interrupt between them moves the
  record later by that interrupt's length, a few microseconds. That lengthens the gap before the
  record and shortens the gap after it. It is immaterial at 250 and 2000 ms; no change needed.
- O2 for the next count: read `wdg_gap_max_ms` on the pre-restart line for T-A1-15, T-A1-85 and
  T-A1-94. It should be about 250 ms there, and well under 2000 ms in any case.

## Verdict

CLEARED, no findings. The cleared fw head is 33e311f0.
