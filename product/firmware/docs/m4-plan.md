# M4 on fw/v2: the TX enable path (hand-over for fw-m3)

Design note, no code. ON8ST gave the go for M4 and accepted every proposed decision (0084-0115)
on 2026-12-05 (spec/draft bc0335a; 0094 (b), 0115 (a): the run-time TX path is in r1.0); fw/v2
holds them from 3ec96ce. It maps spec's `analysis/m4-firmware-tx-path.md` (spec/draft aafab16) onto
this tree: which modules each part touches, the order of work, the host and emulator tests each
step needs, and the gates. Section numbers in brackets (§1 to §7) are that analysis's. The code map
is `ARCHITECTURE.md`, the safety case `SAFETY.md`.

## 0. Where fw/v2-m1 stands (2026-12-05)

- **Step 1 done** (d3c9129..7dc0a5e): `Measured` and record `tx` bit 4 come from the stored set
  and the build's part of the freeze rule (`radio::calset::measured_of_set`, `values::tx_bit_4`,
  `safety::freeze`, one judgement for the write's 48 and bit 4); the `SET_CALIBRATION` reply's byte
  32 and IDENTIFY tag 20 follow it. The build holds no part of the rule (`freeze::BUILD_HOLDS`
  empty, every `BUILD_P_*` `None`), so bit 4 is 0 and every arm `NOT_CALIBRATED`, as before.
- **Step 2, the rules done, the pins refused** (`safety::keyseq`): the A3.9a item 4 key and unkey
  order as data, `run_key` refusing with nothing moved unless `PinFacts::complete()`, a failed step
  unkeying all. `FACTS` holds HIS 85 "Keying" and HIS 80 (gate review 12, his 4f058e5, checked
  again on 2026-12-05): the T/R TX levels (PF4 low; PF6, PC7, PH11 high, PROBABLE) and the FPGA
  transmit enable in configuration byte 0. Still open, so still refused: SEND (which T/R line),
  the chain B TX bits of the front end, the enable's bits in byte 0, and HIS question 3 (whether
  PA10 drops all of chain A; `chain_a_oe_per_key`). `BoardRf::key` keys nothing.
- **Step 3, host rules done** (`safety::relays`, wired into `KeyPath`): the RF-path state, the
  bounded wait `t_rf_off` + `t_settle` in both modes (0116), refusals, RF gone by threshold or
  guard, the 98.75 ms check; `calset::relay_timing_of_set` decodes P-RF-2 (set) and P-RF-3
  (build). The board does not call `set_relays` yet: it needs P-RF-3 in the build and the
  receive state of P-RF-1's filter plan. `p2.rs` key context still has `rf_path_ready: false`.
  Key-path gaps of fw-m2's PLAN 23 map closed: `ATU_TUNE` during a wait is `KEYED` (T-A3-56), an
  RF-path change during a wait refuses the edge and applies (T-A3-30), the tune cycle keys
  through the relay wait and ends with `ATU_STATE` 4 if the wait ends without a key (A3.9b).
  Byte 1443 (P-RF-4) applies before the same packet's edge, and a new step during a wait
  refuses the waiting edge (`frontend::high_priority`; A3.9a item 3).
- **Step 4**: the rules and host tests are in (`drive_in_force`, lowest of the four bounds at
  once, one path for every source, REDUCE). The board's DAC channel 1 write waits on step 2.
- **Step 5**: done (measurement build), except its emulator half.
- **Asserts in `main.rs`, both kept**: `BoardRf::key` keys nothing until ON8ST's go for keying
  on a radio (its removal its own reviewed commit); the build holds no part of the freeze rule
  until board values are measured and built in. The FPGA bus gate is closed.

## 1. Modules each part touches

| Part (analysis) | Crates (rules, host-tested) | Board (actuator) |
|---|---|---|
| Arm, record `tx`, freeze rule (§1) | `safety::tx`: `Measured` and `Calibration` built at run time from the stored set (and the build's board values under 0094 (b)), not the `MEASURED` constant; `radio::record` (`tx` bit 4 at the next session); `radio::mgmt::write` (SET_CALIBRATION reply byte 32); `update::stage` with `radio::mgmt` (arm and UPDATE_BEGIN as one decision) | `main.rs` (`TxCore::new` from the set at start); `mgmt_init.rs`, `net.rs` (`cal_write` re-derives it); the boot counter in `nv.rs` for the tokens |
| The set at run time (§2) | `radio::calset` (every Annex P entry decoded and range-checked, 48 on any failure); `radio::record::apply_sen` (0095); the sensor laws from the stored P-SEN-1 per band (`calset::sensor_cal_for`, 0095; on fw/v2); `SENSOR_VALID` rules; per-band set choice (0097) | `telemetry.rs` (the laws from the set instead of `SensorCal::PENDING`) |
| Key sequence and TX path pins (§3) | `safety::safe_state` (`KEY_SEQUENCE_PINS` and the key and unkey order as data); `safety::txpath` (paused only for the sequence, 0088); `safety::keypath` (`Keyer` calls in order) | `BoardRf::key` and `BoardRf::unkey` (the pin writes: bias and chain A, T/R and RX attenuator, `t_settle`, SEND, the RF delay, RF); `board/common/src/safe.rs`; the PA DAC writes; `fpga.rs` behind the bus permit for RF itself |
| Relays and settle (§4) | `safety::keypath` (the RF-path state per `tx_band` entry, the bounded wait, deferral, refusals); `safety::tx` (`KeyContext::rf_path_ready` from that state, not a constant) | the relay drivers (band relays, ATU and antenna once P-ATU-1 and P-ANT-1 exist); `p2.rs::key_ctx` |
| Drive (§5) | `safety::keypath::drive_in_force` and `safety::drive` (0085 cap, 0086 reductions; on fw/v2); `safety::limits` (`cap_mw`, `lower_drive`; thresholds from the set); `safety::cw` (CWX on the same drive path) | DAC channel 1 every pass from `drive_in_force`; the DUC sample scale through `fpga.rs`; the PEP estimate on the DUC samples (A3.4c) |
| Measurement build (§1, §2; 0105, 0112), on fw/v2 | the feature `measurement` in `safety` and `radio`, never default; `SET_MEASUREMENT_FLAG` 0x0070 (16 in a release, which holds none of its code); the caps and the provisional limits (`Thresholds::provisional`) | `board/app/src/measurement.rs`: the flag to the TX core and the key path, the power cap as a C-3 limit per band, the drive cap, the bias from P-PWR-5 of the set; `check-no-test-text.py` forbids its text; `build.sh` tests and builds it as a check |

## 2. Order of work

Each step lands as its own reviewed commits, with its host tests, and is run on the emulator
before the next. The order is the analysis's §7, mapped onto this tree.

**Step 1: the set decides TX (§1, §2), register-level only.**
- `Measured` from the stored set, re-derived at start and on every calibration write. Record bit 4
  at the next session. The SET_CALIBRATION reply's byte 32 from the set.
- Every Annex P entry decoded with its rules (48): on fw/v2 for the Table P-1 encodings (0095,
  0106) and P-SEN-1 into the record and the sensor laws; left for this step: `Measured` from the
  set's unit values and the build's board values (0094 (b)), and P-ATU-1 once HIS-08 fixes it.
- Keep the compile-time assertion in `main.rs` until step 2 replaces `BoardRf::key`. Until then a
  complete set still keys nothing: `rf.key` returns false, so TX_STATE bit 0 stays 0.
- Host tests:
  - every refusal order of B10.2 item 3 with a run-time set;
  - an incomplete set at every missing parameter of the freeze rule, and bit 4 only from the next
    session;
  - the 48, 57, 50, 58 statuses (T-A1-63, T-A1-75 as host tests);
  - P-SEN-1 decoding (T-A1-102), Table P-4 (T-A1-105).
- Emulator: T-B10-03, T-B4-18, T-B10-41, -42, -L01 (locked, unchanged); T-B10-02, -04, -05, -20
  and T-A1-63 with a simulated set (register answers only).

**Step 2: the key sequence keying into nothing (§3).**
- `BoardRf::key` and `unkey` write the A3.9a item 4 order from `safe_state` data, behind a build
  switch. The RF step itself stays behind the closed FPGA bus gate, so there is still no RF.
- The pause is in place (0088, on fw/v2): the sequence calls `safe::pins_out()` before its first
  pin and `safe::pins_back()` after its last, and `KEY_SEQUENCE_PINS` must list exactly the safety
  pins outside the TX path check that the written sequence moves (the assertion's text says so).
  Remove the compile-time assertion only in this step, with a review.
- Host tests:
  - the sequence order as data against a recording `Keyer` (every pin, each once, in order);
  - the unkey order;
  - the hold check paused only for the sequence's pins;
  - the bias settle inside B10.5's key latency.
- Emulator:
  - T-A3-06, T-B10-L11 (power-on, unchanged);
  - T-A3-61 (armed, a forced pin);
  - T-A3-21 and T-B10-13 on `hw.trace` and `hw.observe`;
  - T-A3-69 (was T-A3-E01) and the SEND halves of the coverage audit's E-tests, each with a
    positive control (the same sequence with the refused condition removed must key: the
    E-test review of 5091f73).

**Step 3: relays and settle (§4).**
- The RF-path state per `tx_band` entry, `t_settle` (P-RF-2) and `t_rf_off` (P-RF-3), the
  bounded wait and its refusals, `rf_path_ready` from it.
- Host tests: the 13 A3.9a, 2 A3.1b and 4 A3.9 rules as host tests on simulated P-RF-2/3, the
  bound at `t_reset_wait`, and the boundary of every wait (the boundary script, `tools/`).
- Emulator: T-A3-70, -75, -76 (were -E02, -E07, -E08) on `rf.log` with simulated P-RF-2/3; T-A3-54 if the
  emulator models a settle per relay.
- **Board wiring, still to do** (the rules are in `safety::relays` and `KeyPath`; the board calls
  none of it):
  1. At start and on every calibration change (`p2.rs` `calibration_changed`):
     `key.set_relays(calset::relay_timing_of_set(set).map(|t| Relays::new(t, rx)))`, where `rx` is
     the receive state of the DDC0 frequency in force. Needs P-RF-2 in the set and P-RF-3 in the
     build (`BUILD_P_RF_3`); without them `None`, so no relays and no key (fail closed).
  2. The receive state: `KeyPath::rx_state_changed` takes it (fw-m2 2c5b82c); only the map is
     left, from the DDC0 frequency to `PathState::Rx(segment)`, the chain B band-pass segment and
     preamp of the filter plan (P-RF-1; HIS-07, HIS 85 chain B bits MEDIUM to HYPOTHESIS). Until
     then each `tx_band` entry is its own TX state (`KeyPath::state_of`) and the relays start
     from `relays::RX_UNKNOWN`.
  3. Every pass: `key.poll_relays(now, ...)` beside `key.tick`, with the forward power of the last
     sample (`last_fwd_mw`, RF gone in threshold mode).
  4. The actuator: when `Relays::state()` changes, write the state's relays: chain A bits 0-6 (the
     TX low-pass filter of the band, HIS 85 HIGH) and chain B's segment bits (MEDIUM to
     HYPOTHESIS), through `safe.rs` so the TX path check knows them; chain A bit 7 and PA10 stay
     the key sequence's (step 2), never a relay command. ATU and antenna latches wait for P-ATU-1
     and P-ANT-1 (board values, 0122).
  5. `p2.rs` key context: `rf_path_ready` stays `false` without relays; with them
     `KeyPath::key_through_relays` sets it once settled.
- Done on the host (fw/v2-m1): point 1 (`calset::relays_of_set` in `calibration_changed`,
  the stored P-RF-2 through `held_value`), point 3 (`poll_relays` in `p2.rs` tick), point 5
  (`rf_path_ready` only from the relays). A measurement build closes every band without a
  confirmed chain A bit (`provisional_rf::closed_mask` in `mgmt::write::closed_bands`, so
  `KeyPath::set_closed_bands`; 0123), and its relays come from `provisional_rf::relays_of_set` (`p2.rs`,
  measurement build only): check 0.7's encoded P-RF-2 and P-RF-3 built in unchanged (ctl derives
  them, the firmware only decodes), the set's held P-RF-2 first; `None` until 0.7, so the
  release route.
- **What blocks it:** P-RF-1 (filter plan, HIS-07), P-RF-2 (set) and P-RF-3 (build), measured on
  the radio (protocol 4); the chain B bit meanings (HIS 85); and step 2's pin facts for chain A
  bit 7. Points 1, 3 and 5 can be built on the host now with simulated values; 2 and 4 need P-RF-1
  and the chain B bits.

**Step 4: drive (§5).**
- DAC channel 1 from `drive_in_force` every pass, capped at the key (0085), with REDUCE and the
  fold-back caps on it (0086), and the closed loop. The rules and their host tests are on fw/v2;
  this step is the board's DAC write.
- Host tests: the four bounds at once, with the lowest winning (fw-m2's F1-a, a property test);
  CWX and PTT on the same path; the 200-210 ms UNKEY backstop (the limits tests exist).
- Emulator:
  - T-A3-71 (was T-A3-E03; the pa_dac code at the key);
  - T-B10-48's code half;
  - T-A3-18 and T-A3-37 for the order;
  - the sensor rows (T-A3-11, -12, -32, -33, -39 to -41, T-B10-06) only once the emulator can
    feed sensor words (coverage audit O1).

**Step 5: the measurement build (0105, 0112): on fw/v2.**
- Done in fw-m2's c95f54b and the merge 3ec96ce: the feature, never default; the flag command;
  the bias from P-PWR-5; `check-no-test-text.py` keeps its text out of every product image.
  `build.sh` runs its host tests and builds it as a check (6e88881); a release holds none of its
  code (1c000bb). No image of it is in `out/`: a measurement image for the emulator or the radio
  is a build of its own, on request.
- Emulator, still to run: T-A1-104's release half (16), T-A1-106 with `hw.trace` of DAC channels
  2, 7 and 8 (a measurement image).

## 3. Gates

| Gate | What it holds back | Who opens it |
|---|---|---|
| ON8ST's go for the TX enable path (PLAN 33) | starting any of the steps | given 2026-12-05 (with 0084-0115 accepted) |
| The FPGA bus permit ([HIS] HIS 80; `fpga_gate`) | any DUC sample or CW waveform, so any RF, also on the emulator's DUC side | the HIS clearing the bus timing |
| The compile-time assertions in `main.rs` | `BoardRf::key` keying anything; a build holding part of the freeze rule | the first on ON8ST's go for keying on a radio, its own reviewed commit; the second once board values are measured and built in |
| The pin facts (`keyseq::FACTS`) | the key sequence's pin writes | HIS answers: SEND, the chain B TX bits, the FPGA enable's bits, question 3 |
| The freeze rule (Annex P) | bit 4 = 1 and any arm on a real unit | the unit's measured values in its set (and the board values in the build under 0094 (b)) |
| 0093, P-SYS-1 | the first key on the radio (not a firmware feature, analysis §6) | P-SYS-1 shown on the board, or a mitigation ON8ST decides |
| Drill F1 (P-SYS-5) | installing on a radio at all | the drill on the radio |
| P-ATU-1, P-ANT-1 | the ATU and antenna relays (the tune cycle keeps failing at once until then) | the measurements |

Everything in steps 1 to 5 can be built and tested on the host and the emulator without the
radio. The first key on a radio waits for the last four gates.

## 4. Rules for the work

- Each step's rules go into the crates with host tests first. The board only moves values.
- Every new threshold or time gets a boundary test (value, one below, one above). Run
  `tools/boundary_mut.py` over safety before each step lands, never in a shared clone.
- No step weakens the lock while its gate is closed. With the FPGA gate closed and the set
  incomplete, the image must still answer `NOT_CALIBRATED` and key nothing. The tb E-tests then
  report "no SEND" as lock evidence only.
- `SAFETY.md` and `CHANGELOG.md` change with each step: the hazard rows, and what only the radio
  can show.

## 5. The run-time TX path on the host, what is left (2026-12-07)

The coordinator's order: 0115 (a)'s run-time TX path, host side, as far as no HIS fact or
measurement blocks it, behind the locks (`BoardRf::key` keys nothing; both `main.rs` assertions
stay); each step its own commit. Checked against the analysis §1 to §5 at fw/v2-m1 f5e9e47.

**Already built** (no step needed): step 1 (§1); all of §2 that needs no board value (unit ids only,
board and "—" ids 48, statuses 57/50/58, `SENSOR_VALID` bits, the per-band laws with the
safety core's included, 62 and `NOT_CALIBRATED` until the set holds a value, P-PWR-5 under the
flag; T-A1-63, -64, -75, -102, -105, -106 as host tests); step 2's order and its refusal
(`keyseq`); step 3's points 1, 3 and 5; step 4's rules and host tests (`drive_in_force`, the four
bounds at once, CWX on the same path, REDUCE and the UNKEY backstop).

**Steps now, each its own commit:**

- **H1. Boundary mutation over the TX path** (section 4's rule, never run on this tree's TX path
  as a whole): `tools/boundary_mut.py run safety` in a work tree of its own, then radio's TX-path
  files (`calset`, `regmap`'s limits, `mgmt/write`'s caps). Each surviving mutant in non-test code
  gets a boundary test (the value, one below, one above), or is written down as equivalent with
  the reason. One commit per module.
  Done (2026-12-06), both builds (`--features measurement` too: a measurement build's code is
  judged only by its own tests). safety: 16 survivors, 7 killed by a boundary test, 9 equivalent
  (drive, limits, freeze; counters, logring, rx_frame, timekeep). radio's TX-path files: calset
  10 (8 killed, 2 equivalent), regmap 3, telemetry 6 (5 killed, 1 equivalent), provisional_rf 2,
  `mgmt/write`'s measurement cap 1; each commit names its survivors and why the equivalent ones
  are. Left outside the TX path: radio's `ddc` (a compile-time assertion), `gaps`, `mgmt.rs`,
  `notice`, `mgmt/write`'s `READ_LOG` paging (8 survivors, reports in `.work`).
- **H2. The tool's site list**: `boundary_mut.py` counts `src/keypath/tests/radio.rs`, test code
  in a `tests` folder under `src`, as sites (26 of 124 in safety); skip it, as its other test code.
- **H3. `SensorCal::from_entries`**, the unused stub of §2: removed (the laws come from
  `calset::sensor_cal_for`).

**S2 (fw-m3, PLAN 33, from 2026-12-08):** the board wiring behind the locks, one commit each:
S2-1 the step-to-pin table (done, c7f00f4: `keyseq::key_moves`, `unkey_moves`, `send_moves` and
the compile-time check against `KEY_SEQUENCE_PINS`); S2-2 `BoardRf::key` and `unkey` through
`run_key` and `run_unkey` (done: `safe::KeySequence`, no key step written); S2-3 DAC channel 1 from
`drive_in_force` (host side done: `Keyer::drive_level`, `keyseq::drive_code`
and `DriveWriter`; the board's SPI2 PA DAC writer waits on the DAC word format in the HIS and a
reviewed SPI2 exception in `forbidden.rs`); S2-4 the bias
settle as a pin fact inside B10.5's key latency (done: `PinFacts::bias_settle_us`,
`keyseq::within_key_latency`, `run_key` with the relays' timing); S2-5 the relay actuator for chain A's filter bits (host side done:
`Keyer::relay_state`, `KeyPath::sync_relays`, `keyseq::chain_a_frame`; the board's SPI1 write and
chain B wait).
An emulator image that keys (S2-6) is a no-go until spec and ON8ST decide it.

**For the key steps (S2 item 4; not built until 0129 or the HIS facts):** fw-m2's read-only
review of the TX path (2026-12-08, a3934e7..4ba0a84 plus fca1156, 3d6da99, c372db8;
g7250-fw-m2's `.work/reports/review-m3-txpath-4ba0a84.md`) found no blocker. F1 and F4 are fixed
(a88701a, 16b5b81). These are to be built with the key steps:
- **F2 (low-medium).** A failed `drive_level` write while keyed calls `safe::reassert()` outside
  the unkey sequence: no RF off at the FPGA, no RF-gone wait, the T/R lines back to RX while RF
  may be on (against HIS 85 "no switch back to receive while RF is present"), `PINS_OUT` cleared
  while the key path still holds the key, and `DriveWriter` keeps the failed code as written, so
  it is never tried again. To build: `drive_level` reports the failure, and the key path unkeys
  (a fault reason), so that `run_unkey` runs RF off, RF gone and the pins back. The minimum is
  `run_unkey(&mut BoardSequence)` in place of `reassert`. Built (spec 5fdd109, T-A3-79): not a
  plain unkey but an internal error: a failed drive write at the RF step or while keyed raises
  INTERNAL_ERROR ("pa_dac"), whose fault entry unkeys (reason 5), drops the arm (reason 6 FAULT)
  and refuses arms until a reset; `DriveWriter::failed` keeps the code from counting as written.
- **F3 (low).** `RfOff` (the FPGA write) and `RfGone` (the wait for `t_rf_off` or `P_rf_off`,
  A3.9a item 1) do nothing on the board; nothing ties them to the key steps. To build with the key
  steps: RF off through `fpga_gate`, and `unkey_step(RfGone)` with the relays' timing (as
  `run_key` has it); add both to the first `main.rs` assertion's text, so a build that fills in
  the key steps cannot leave them out. Built: `keyseq::UnkeyRun` (RF off at once; RF gone by
  `t_rf_off` or `P_rf_off` judged at each pass; then the rest and the pins back; at once without
  an RF step; `t_reset_wait` with RF on and no timing); `Keyer::unkey_poll` at every pass
  (`KeyPath::tick`); the board's RF off is `rx::key_frame(false)` after the drive to 0; a key is
  refused, with no reassert, while an unkey waits; both named in the first assertion's text.
  fw-m2's review of items 1-4 (K3): in threshold mode the wait had no time bound, and with the
  sensor lost (no reading) it never ended. Now (spec 7421728) with no reading RF counts as gone
  `t_rf_off` after the unkey (P-RF-3's decay bound, 0116) and the sequence goes on; the missing
  reading is its own fault, SENSOR_IMPLAUSIBLE, from the plausibility check (Table A3-2). With a
  reading at or above `P_rf_off`, `t_reset_wait` after the unkey `UnkeyPoll::AtBound` is told
  once, the board raises RF_NOT_KEYED (A3.9a item 1a) and the run waits on (HIS 85).
  K3a: "no reading" is no reading since the unkey; a pass without one after a reading goes by
  that last reading, so one sample without a reading never ends the wait while the last was at
  or above `P_rf_off`.
  K2: the 0x01 builder takes a change only once its frame is on the bus (`rx.rs`: receive and
  key frames), and RF off reports its result (`SeqActuator::rf_off`); a failed RF off while RF was
  on raises INTERNAL_ERROR ("rf-off") and the run retries it at each pass, moving nothing else
  until it succeeds (no T/R move with the FPGA's transmit enable on); the wait counts from then.
  K2a: the retry has no end of its own; in threshold mode a reading below `P_rf_off` (RF measured
  gone) ends it and the rest follows. Guard mode, 0131 (a) accepted (A3.9a item 1c, T-A3-80):
  at the first failure the bias goes safe at once (PB14 low, then DAC 2, 7, 8 to 0) and RF gone
  counts `t_rf_off` from then, in both modes RF gone counting from that moment. Open (asked of
  emu as a HIS question): whether PB14 low or the 0 writes alone are enough; both are done.
  RF off stays owed past such a run (`UnkeyRun::rf_off_owed`, fw-m2's N1 on K2a): tried at each
  pass until it succeeds, the builder's transmit bits cleared only then, no key meanwhile.
- **N1.** The vendored embassy `blocking_write` already spins on TXC with no limit, inside the
  `free()` of `pa_dac.rs` and `spi1.rs`, so their 100 000-step bound never acts: a stuck TXC hangs
  with interrupts off until the IWDG resets the board (then PB14 floats high by the DAC's pull-up
  until `apply_at_reset`, HIS 85's known exposure). For the key steps: a bounded transfer of our
  own (write DR, then a bounded TXC wait), or the comments corrected. Since fw-m2's I1 the
  transfers run under a thread-mode lock with interrupts enabled, and our TXC wait is bounded in
  time (100 us); the driver's own wait stays unbounded, so a stuck TXC now stalls the net task
  (interrupts and the TX path check still run) until the IWDG resets the board.
- **N2.** A drive change reaches DAC channel 1 only at the next `tick` (`KeyPath::tick` gives
  `drive_level`), not on the sample or packet that caused it. net.rs runs `p2.tick` before
  `read_hp` in each pass, so a new byte 345 read in one pass acts at the next pass's tick: about
  `TICK_MS` (2 ms) plus one pass, not within 1 ms (fw-m2's check of 1ce67e5). REDUCE acts at the
  same tick. Inside Table A3-2's reaction times; to keep in mind for T-A3-71.
- **I1** (fw-m2's integration check, fixed): `spi1::shift_then` (about 9 us) and
  `pa_dac::write_drive` ran inside `cortex_m::interrupt::free`, which masks DRDY (18.9 us period,
  about 4.7 us left for others): a second DRDY folded into the pending bit and was lost (B11.7).
  Both now lock with a thread-mode mutex (every caller is in the net task), refuse a call with
  PRIMASK or BASEPRI set, and SPI2 runs at 4 MHz (one word 4 us); a build check keeps every
  critical section in the board crates free of these calls. Both stay inert until their first
  transfer (a release writes nothing), as reviewed in S2-3 and S2-5.
- **I2** (fw-m2's integration check, a rule for the key steps, not built): the FPGA's 0x01 frame
  would get two writers, `rx_frame::config_frame` and the key sequence's `FpgaTxEnable` (byte 0),
  and the key steps' FPGA writes share the bus with the DRDY reads. Rule: one builder of the 0x01
  frame (the key sequence sets its TX enable bits through `rx_frame`'s builder, which holds the
  whole frame), and the DRDY reader paused (DRDY interrupt off, any read in progress finished)
  around each key-step FPGA write, then resumed; a host test of the frame builder with and
  without the TX bits, and a guard that only the builder writes 0x01. Part one built (I2a):
  `rx_frame::ConfigFrame` is the one builder (the receive frame, the transmit bits over byte 0,
  refused while the HIS gives no bits, not byte 0, before a receive frame, or where the receive
  frame already sets a bit); `config_frame` is crate-private; rx.rs writes only the builder's frame
  (`rx::CONFIG`); build check `one_builder_of_the_0x01_frame_and_only_rx_rs_writes_it_i2`.
  Part two built (I2b): `rx::key_frame(tx_on)`, the key steps' 0x01 write (`FpgaTxEnable`,
  `RfOff`), through the builder and `keyseq::write_key_frame`, which stops the DDC0 reader before
  the write; false at once without the bus permit or the HIS's bits (both today). Since fw-m2's
  K1 the reader is left off: the DDC0 pass restarts it at its next pass through `reader_was_off`,
  dropping the partial packet and skipping at least one number without byte 30 bit 0, a planned
  discard (spec 7421728; A3.9a item 4, B11.7); a restart inside `key_frame` hid the gap from the
  DDC0 pass. Host test
  `a_key_step_s_frame_is_written_with_the_ddc0_reader_stopped_and_left_off_for_the_ddc0_pass_i2_k1`.
  Called by RfOff (F3); the key step `FpgaTxEnable` will call it.
- **fw-m2's review of 4a88615 and 31bac29** (fixed): R1, `safe::drive` and `safe::input_pull_up`
  read-modify-write the GPIO configuration registers, and since I1 their thread-mode callers (the
  relays' latch pulse, an SPI bring-up's pins) can be preempted by the TX path check's reassert on
  the same port, whose writes a stale read would undo: their configuration writes, and the pin
  configuration of each SPI bring-up (`crate::pin_config`), now run in one short critical section
  each; the level is one atomic BSRR write, and no transfer runs in one. N1, a call from a
  handler is refused (`interrupts_masked` reads VECTACTIVE), where the thread-mode lock would
  panic. N2, the end-of-transfer wait (100 us) cannot fail by a preemption:
  `keyseq::bounded_wait` reads the time before TXC, so a preemption (DRDY's handler takes about
  14 us of each 18.9 us while DDC0 streams; the TX path check's pass at priority 6) only makes
  the wait end later. The bound itself only has to cover the hardware's own end of transfer after
  the driver's write returns, at most one frame: 8 us on SPI1 (1 MHz), 4 us on SPI2 (4 MHz), a
  margin of 12 times or more; a false fail would need TXC still clear on a read after 100 us.

**What blocks the rest:**

| Part | Blocked by |
|---|---|
| Step 2: `BoardRf::key` and `unkey` writing the A3.9a order; the bias settle inside B10.5's key latency (host test) | `keyseq::FACTS`: SEND, the chain B TX bits, the FPGA enable's bits in byte 0, HIS question 3; the bias settle time (HIS-12); then ON8ST's go and a review to remove the first `main.rs` assertion |
| Step 3: points 2 (the receive state per DDC0 frequency) and 4 (the relay actuator) | P-RF-1's filter plan (HIS-07), the chain B bit meanings (HIS 85); P-RF-2 and P-RF-3 measured (protocol 4) |
| Step 4: DAC channel 1 from `drive_in_force`, the DUC sample scale, the PEP estimate | step 2's pins (SPI2, the PA DAC) and the FPGA bus gate (HIS 80) |
| The build's board values of the freeze rule (`BUILD_P_*`), so bit 4 on a unit | the measurements on the radio, by a spec change (0094 (b)); then the second `main.rs` assertion |
| ATU and antenna relays | P-ATU-1, P-ANT-1 (0122) |
