# Vendored crates

## embassy-stm32 0.6.0

- Source: crates.io `embassy-stm32` 0.6.0 (MIT OR Apache-2.0, https://github.com/embassy-rs/embassy),
  copied unmodified from the cargo registry; `Cargo.lock`, `.cargo_vcs_info.json` and `.cargo-ok`
  left out. Used through `[patch.crates-io]` in the workspace `Cargo.toml`.
- Licence: MIT OR Apache-2.0 (`license` field of its `Cargo.toml`). The crates.io package ships
  no licence files, so `LICENSE-MIT` and `LICENSE-APACHE` were added from the Embassy
  repository at tag `embassy-stm32-v0.6.0` (raw.githubusercontent.com/embassy-rs/embassy),
  unmodified; they carry the notice "Copyright (c) Embassy project contributors". Every changed
  file is marked at the change with `G7250 PATCH` (Apache-2.0 section 4(b)); the changes are
  listed below.
- Four local changes, each marked `G7250 PATCH (<name>)` at the change and described in its own
  section below:
  1. `no-backup-domain` in `src/rcc/bd.rs`: `LsConfig::init` returns at once;
  2. `supply-once` in `src/rcc/h.rs`: `init` no longer writes PWR_CR3 on the RM0468 parts;
  3. `time-over-flash` in `src/time_driver/gp16.rs` and `src/lib.rs`: a module `g7250` with
     access to the time driver's counter, half-period flags and period;
  4. `late-interrupt` in `src/time_driver/gp16.rs` and a new file
     `src/time_driver/g7250_late.rs`: the driver's interrupt counts the half periods it was held
     off for.

### Why

On the STM32H7, `embassy_stm32::init` always calls `LsConfig::init` (`src/rcc/h.rs`), whatever
the configuration. With any `LsConfig`, including `LsConfig::off()`, that function

1. sets `PWR_CR1.DBP` (lifts the backup-domain write protection),
2. writes `PWR_BDCR.BREN` (Backup SRAM retention; off unless asked), and
3. if `RCC_BDCR` does not already hold the RTC set-up it wants, resets the whole backup domain
   with `RCC_BDCR.BDRST`, which clears the RTC and its backup registers.

[HIS] HIS 15 rule 4 (`9d10e72`): new firmware MUST NOT use the Backup SRAM or the RTC backup
registers; the factory firmware reads the Backup SRAM at boot, and the bootloader's use of the
backup domain is unknown. Changing retention or resetting the domain would change what the
factory firmware finds after a return to stock (decision 0024 R1, 0028).

With the patch, init leaves the backup domain untouched and reports no RTC clock. The firmware
uses no RTC. The IWDG starts the LSI itself, so it does not depend on this function.

Found in a local smoke run of milestone F1, 2026-11-21: the application stalled in
`LsConfig::init` waiting for `LSIRDY`, which is how the call came to light.

### Check

`crates/layout/tests/forbidden.rs` (`vendored_embassy_keeps_backup_domain_patch`) fails if the
marker is missing.

### Second change: `G7250 PATCH (supply-once)` in `src/rcc/h.rs`

- On the RM0468 parts (STM32H72x/H73x) `init` no longer writes PWR_CR3. Its supply bits are
  write-once per power-on and a configuration that does not match the board can stop or harm the
  part ([HIS] HIS 10, `d199d33`). The G7250 boot stage sets them once, explicitly
  (`g7250_safety::supply`: keep if already the board's configuration, write only from the
  power-on value, otherwise hold the safe state), and the application calls `init` only after
  checking that PWR_CR3 holds that configuration and ACTVOSRDY is set.
- The waits on ACTVOSRDY and VOSRDY are bounded (2 000 000 polls); a timeout panics, and the
  G7250 panic handler puts the safe state back and lets the watchdog reset the MCU.
- `crates/layout/tests/forbidden.rs` (`vendored_embassy_keeps_supply_patch`) fails if the marker
  or the bound is missing.

### Third change: `G7250 PATCH (time-over-flash)` in `src/time_driver/gp16.rs` and `src/lib.rs`

- A module `g7250` with access to the driver's counter, its two half period flags and its period,
  so that the application counts the half periods of a flash operation. A sector erase runs with
  interrupts masked for seconds, and the driver's interrupt can count at most two of them
  (32.768 ms each) afterwards: time was lost, and it could step back. The rules are in
  `g7250_safety::timekeep`, host-tested. The driver's own code is not changed.
- `crates/layout/tests/forbidden.rs` (`vendored_embassy_keeps_time_patch`) fails if the marker or
  the application's use of it is missing.

### Fourth change: `G7250 PATCH (late-interrupt)` in `src/time_driver/gp16.rs`, new file `src/time_driver/g7250_late.rs`

Our change to the vendored embassy-stm32: unlike the third, it changes the driver's own code
(`on_interrupt`).

- Upstream, the interrupt counts one half period per flag it finds (overflow, halfway). Held
  off longer than a half period (a stall on a flash fetch, a long critical section), it finds
  both flags and counts two, however many half periods went by. After an odd number of three or
  more, the period's parity disagrees with the counter's half, and `now()` steps back by
  65 536 ticks at the next boundary: `Instant` arithmetic then overflows. This is how T-A1-85
  panicked on 3f4508ed: the erase ran on after the flash driver gave up, the fetch stalled, and
  the late interrupt counted two (fixed for the flash path in 7ceae91b; replayed in
  `g7250_safety::timekeep`'s tests).
- With the patch, the interrupt reads the counter's half with no boundary between it and the
  flags (read the counter, the flags, the counter again; again if its top bit changed). With both
  flags set, it counts three instead of two when two would leave the parity wrong
  (`g7250_late::half_periods`). The time is never counted ahead and never goes back.
- It fixes the parity, not the count. An interrupt held off for k half periods still leaves the
  time late from then on: by k - 2 half periods for an even k of 4 or more, and by k - 3 for an
  odd k (3: none). Only `g7250_safety::timekeep` counts a whole span, around flash operations; a
  hold-off elsewhere (a long critical section, a higher-priority handler) still loses that time.
- `g7250_late.rs` is new, ours, MIT OR Apache-2.0 like the crate, with no dependencies.
  `g7250_safety` includes the same file (`crates/safety/src/lib.rs`, `timekeep_late`, in every
  build): `timekeep::begin` counts the half periods pending before a flash operation with it,
  as the interrupt would (fw-m2's R1 on d3d8433c), and its host tests model the driver with it: `an_interrupt_held_off_for_3_4_or_5_half_periods_loses_time_but_never_steps_back`
  and the T-A1-85 replays.
- `crates/layout/tests/forbidden.rs` (`vendored_embassy_keeps_late_interrupt_patch`) fails if the
  marker, the file or its use in `on_interrupt` is missing.
