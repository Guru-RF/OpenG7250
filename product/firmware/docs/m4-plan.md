# M4 on fw/v2: the TX enable path (hand-over for fw-m3)

Design note, no code. It maps spec's `analysis/m4-firmware-tx-path.md` (spec/draft aafab16) onto
this tree: which modules each part touches, the order of work, the host and emulator tests each
step needs, and the gates. Section numbers in brackets (§1 to §7) are that analysis's. The code map
is `ARCHITECTURE.md`, the safety case `SAFETY.md`.

## 0. Where fw/v2 stands

- **TX is locked at compile time.** `safety::tx::MEASURED` is `Measured::NONE`, so
  `Measured::complete_for_tx()` is false. No `Calibration` and no `KeyPermit` can exist, and every
  arm is answered `NOT_CALIBRATED` (record `tx` bit 4 = 0).
- **The board keys nothing.** `BoardRf::key` in `board/app/src/main.rs` keys nothing. A
  compile-time assertion there stops a build whose `MEASURED` is complete until the A3.9a key
  sequence is written.
- **The rules are mostly built and host-tested in `crates/safety`, but inert:**
  - the arm (`tx`), the key path and keyer (`keypath`, `cw`), the stale-packet filter
    (`hp_order`);
  - the limits evaluator with pending thresholds (`limits`), the TX path check (`txpath`), faults
    and counters.
- **Not on fw/v2, on fw-m2's prep branches (proposed decisions; they come in when ON8ST accepts
  them):**
  - the single drive value `KeyPath::drive_in_force` with the 0085 cap and the 0086 reductions;
  - `safe_state::KEY_SEQUENCE_PINS` and the paused hold check (0088);
  - P-SEN-1 decoding into the record and `sensor_cal` per band (0095).
  fw-m3 starts from fw/v2 after those merges, not from fw/v2-m1 as it is today.
- **Hard-wired gaps on the board:**
  - `p2.rs` key context `rf_path_ready: false`;
  - the `SET_CALIBRATION` reply's byte 32 is always 0 (`radio::mgmt::write`);
  - the FPGA bus gate is closed (`safety::fpga_gate`), so no DUC sample and no CW waveform reach the
    FPGA.

## 1. Modules each part touches

| Part (analysis) | Crates (rules, host-tested) | Board (actuator) |
|---|---|---|
| Arm, record `tx`, freeze rule (§1) | `safety::tx`: `Measured` and `Calibration` built at run time from the stored set (and the build's board values under 0094 (b)), not the `MEASURED` constant; `radio::record` (`tx` bit 4 at the next session); `radio::mgmt::write` (SET_CALIBRATION reply byte 32); `update::stage` with `radio::mgmt` (arm and UPDATE_BEGIN as one decision) | `main.rs` (`TxCore::new` from the set at start); `mgmt_init.rs`, `net.rs` (`cal_write` re-derives it); the boot counter in `nv.rs` for the tokens |
| The set at run time (§2) | `radio::calset` (every Annex P entry decoded and range-checked, 48 on any failure); `radio::record::apply_sen` (0095); `radio::telemetry::SensorCal::from_entries` (today `None`); `SENSOR_VALID` rules; per-band set choice (0097) | `telemetry.rs` (the laws from the set instead of `SensorCal::PENDING`) |
| Key sequence and TX path pins (§3) | `safety::safe_state` (`KEY_SEQUENCE_PINS` and the key and unkey order as data); `safety::txpath` (paused only for the sequence, 0088); `safety::keypath` (`Keyer` calls in order) | `BoardRf::key` and `BoardRf::unkey` (the pin writes: bias and chain A, T/R and RX attenuator, `t_settle`, SEND, the RF delay, RF); `board/common/src/safe.rs`; the PA DAC writes; `fpga.rs` behind the bus permit for RF itself |
| Relays and settle (§4) | `safety::keypath` (the RF-path state per `tx_band` entry, the bounded wait, deferral, refusals); `safety::tx` (`KeyContext::rf_path_ready` from that state, not a constant) | the relay drivers (band relays, ATU and antenna once P-ATU-1 and P-ANT-1 exist); `p2.rs::key_ctx` |
| Drive (§5) | `safety::keypath::drive_in_force` (0085 cap, 0086 reductions, from the prep branches); `safety::limits` (`cap_mw`, `lower_drive`; thresholds from the set); `safety::cw` (CWX on the same drive path) | DAC channel 1 every pass from `drive_in_force`; the DUC sample scale through `fpga.rs`; the PEP estimate on the DUC samples (A3.4c) |
| Measurement build (§1, §2; 0105, 0112) | a build feature, never default; `SET_MEASUREMENT_FLAG` 0x0070 (16 in a release); the cap and the provisional limits | bias from P-PWR-5 while keyed; `check-no-test-text.py` extended to its text |

## 2. Order of work

Each step lands as its own reviewed commits, with its host tests, and is run on the emulator
before the next. The order is the analysis's §7, mapped onto this tree.

**Step 1: the set decides TX (§1, §2), register-level only.**
- `Measured` from the stored set, re-derived at start and on every calibration write. Record bit 4
  at the next session. The SET_CALIBRATION reply's byte 32 from the set.
- Every Annex P entry decoded with its rules (48). P-SEN-1 into the record and `SensorCal`
  (0095).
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
- `txpath` paused exactly for `KEY_SEQUENCE_PINS` (0088). Remove the compile-time assertion only
  in this step, with a review.
- Host tests:
  - the sequence order as data against a recording `Keyer` (every pin, each once, in order);
  - the unkey order;
  - the hold check paused only for the sequence's pins;
  - the bias settle inside B10.5's key latency.
- Emulator:
  - T-A3-06, T-B10-L11 (power-on, unchanged);
  - T-A3-61 (armed, a forced pin);
  - T-A3-21 and T-B10-13 on `hw.trace` and `hw.observe`;
  - the proposed T-A3-E01 and the SEND halves of the coverage audit's E-tests, each with a
    positive control (the same sequence with the refused condition removed must key: the
    E-test review of 5091f73).

**Step 3: relays and settle (§4).**
- The RF-path state per `tx_band` entry, `t_settle` (P-RF-2) and `t_rf_off` (P-RF-3), the
  bounded wait and its refusals, `rf_path_ready` from it.
- Host tests: the 13 A3.9a, 2 A3.1b and 4 A3.9 rules as host tests on simulated P-RF-2/3, the
  bound at `t_reset_wait`, and the boundary of every wait (the boundary script, `tools/`).
- Emulator: proposed T-A3-E02, -E07, -E08 on `rf.log` with simulated P-RF-2/3; T-A3-54 if the
  emulator models a settle per relay.

**Step 4: drive (§5).**
- DAC channel 1 from `drive_in_force` every pass, capped at the key (0085), with REDUCE and the
  fold-back caps on it (0086), and the closed loop.
- Host tests: the four bounds at once, with the lowest winning (fw-m2's F1-a, a property test);
  CWX and PTT on the same path; the 200-210 ms UNKEY backstop (the limits tests exist).
- Emulator:
  - the proposed T-A3-E03 (the pa_dac code at the key);
  - T-B10-48's code half;
  - T-A3-18 and T-A3-37 for the order;
  - the sensor rows (T-A3-11, -12, -32, -33, -39 to -41, T-B10-06) only once the emulator can
    feed sensor words (coverage audit O1).

**Step 5: the measurement build (0105, 0112), last.**
- A feature that is never default, the flag command, and the bias from P-PWR-5. `build.sh` builds
  it as a test image, and `check-no-test-text.py` keeps its text out of every product image.
- Emulator: T-A1-104's release half (16), T-A1-106 with `hw.trace` of DAC channels 2, 7 and 8.

## 3. Gates

| Gate | What it holds back | Who opens it |
|---|---|---|
| ON8ST's go for the TX enable path (PLAN 33) | starting any of the steps | ON8ST, through the coordinator |
| The proposed decisions 0085, 0086, 0088, 0094, 0095, 0097, 0105, 0112 | the parts that rest on them (analysis §7 table); a different answer changes that part | ON8ST accepts or answers them |
| The FPGA bus permit ([HIS] HIS 80; `fpga_gate`) | any DUC sample or CW waveform, so any RF, also on the emulator's DUC side | the HIS clearing the bus timing |
| The compile-time assertion in `main.rs` | a build with a complete `MEASURED` before the key sequence exists | removed only in step 2, by review |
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
