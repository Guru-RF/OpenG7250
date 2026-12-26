# M4 on the firmware side: the TX enable path (for fw-m3)

- Status: analysis, 2026-12-01; updated 2026-12-05 to the accepted texts (spec/draft bc0335a:
  0084–0115 accepted by ON8ST on 2026-12-05). Changes nothing normative. Written for fw-m3, who
  starts the M4 TX path; fw's note says none of the TX enable path is on fw/v2-m1 yet. Product side
  only: what the spec asks of the firmware, and which tests judge it. It says nothing about how
  fw/v2 is built.
- **Scope, 0115 (a):** r1.0 includes the run-time TX path. Record `tx` bit 4 comes from the stored
  calibration set (A1.12 item 3), and r1.0 is released only once M4 is closed (0036, 0109). So this
  work is r1.0's, not a later release's. Today's compile-time assertion, which stops a calibrated
  build until the A3.9a key sequence exists, is fw's to lift when that sequence is written.
- Sources:
  - spec/draft bc0335a: A1.12, A3.1a, A3.1b, A3.4, A3.4a, A3.4c, A3.6, A3.6b, A3.9, A3.9a, B10.2,
    B10.5, B10.8, Table A3-2, Annex P (freeze rule, "Measurement build", Table P-1 with its Kind
    column and encodings), Table B8-3;
  - decisions 0085, 0086, 0088, 0093, 0094, 0095, 0103, 0105, 0112, 0113, 0115, all accepted;
  - the catalogue in the tb tree (targets);
  - `analysis/m4-evidence.md` and `analysis/coverage-audit-m1-m5.md`, for what the emulator
    judges.
- "Emulator" below is the RE-side emulator, which runs the firmware image as a black box (0034). Its
  fixtures, as the tb runs use them: `hw.observe` and `hw.trace` (pin levels and DAC writes with
  times), `rf.log` (relay writes), `key.log`, and a full simulated calibration set. "Model" is the
  product-side reference model.

## 1. Arm, record `tx` and the freeze rule

**What the firmware must do.**
- B10.2 items 1–5:
  - push `TX_ARM_TOKEN` at session start and on every change;
  - accept `TX_ARM` = token XOR `ARM_MAGIC` only when every condition of item 3 holds;
  - on refusal, carry the first reason in the order of item 3 (`BAD_TOKEN`, `NOT_RUNNING`, …
    `TX_NOT_IMPLEMENTED`, `NOT_CALIBRATED`).
- Confirm by pushing `TX_ARM_STATE` armed with a new generation, and key only on a 0→1 edge that
  arrives after it.
- Tokens: never 0, 0xFFFFFFFF or `ARM_MAGIC`, and different across resets through the boot counter
  in the store. A build without the store keeps `tx` bit 4 = 0.
- Arm acceptance and `UPDATE_BEGIN` are one atomic decision (A1.8; 0022 §61).
- Record `tx`: bits 0–3 = 1 in r1.0. Bit 4 = 1 exactly when the stored set holds every unit value
  of the freeze rule and the build holds every board value and every fact the rule names (P-TX-1,
  P-SYS-9; A1.12 item 3; 0094 point 6). The record is constant within a session, so bit 4 changes
  only at the next session (B4.7).
- **Measurement build (0105):** the one exception to `NOT_CALIBRATED`, while the measurement flag
  is set. It needs:
  - a build switch that a release never sets: the beta byte non-zero, and the start lines
    "measurement build: P-RF-2 ... P-RF-3 ..." and "measurement build: chain A bits ..." in the
    log (0105 addendum of 2026-12-07; no version string carries `-measure`);
  - `SET_MEASUREMENT_FLAG` 0x0070, authenticated, a **5-byte** request: the power cap (u32, mW PEP),
    then the drive cap (u8, on the P2 drive scale). A power cap of 0 clears the flag; any other
    length gets 17; a first power cap above 5 000 mW, or a first drive cap above 25, gets 48. It is
    refused with 57 in a session and 50 while armed or keyed. The reply is both caps in force. A
    release answers 16;
  - the provisional limits of Annex P "Measurement build".

  The flag is in RAM only and cleared at every reset, session end and fault entry.

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-B10-03 | each arm precondition rejects with its reason | emulator | yes, already |
| T-B4-18 | `tx` bits 0–3 = 1, bit 4 = 0 without a set; `NOT_CALIBRATED` (12), not 11 | emulator | yes |
| T-B10-41, -42, T-B10-L01 (tb) | TX frozen: no arm, DUC I&Q discarded, the record | emulator | yes (pass, locked) |
| T-B10-02, -04, -05, -20 | the arm value, the edge after confirmation, stale tokens, a repeated arm | needs-radio | yes, with a simulated set: register answers only, no RF (the model judges them today) |
| T-B8-17 | tokens differ across `RESTART`, watchdog reset and power cycle | host (model) | yes, if the emulator can power-cycle with the store kept |
| T-A1-63 | `SET_CALIBRATION` statuses 57, 50, 58, 48; a complete set sets bit 4 from the next session | host (model) | yes |
| T-A1-104 (0105) | release answers 16; measurement build arms with the flag only; the 5-byte payload; first caps; drive at or below the drive cap without P-PWR-1 | host (model) | the release half yes; the measurement half needs a measurement build of the image |

## 2. The calibration set at run time (A1.12, 0094, 0095, 0106, 0112)

**What the firmware must do.**
- Validate a `SET_CALIBRATION` as a whole. Each of these gets 48 and changes nothing:
  - an unknown id;
  - a value that does not decode, or that breaks its row of Table P-1. This includes the 0106 rules:
    a used count, time or capacity of 0, a flag outside its values, a P-SEN-2 pair given twice;
  - a value beyond the rating;
  - **a board id or an id marked "—"**: a set holds unit ids only (0094 point 6). P-SEN-3, P-RF-2
    and P-SEN-6 are "unit or board": they are accepted as unit values until a spec change marks
    them board.

  It is refused with 57 in a session, 50 while armed or keyed, and 58 during an update.
- Store the set with a check value in the store of A1.8, kept by `FACTORY_RESET` and by updates.
  Log every write.
- Fill the record from the set, unchanged, at the next session (Table P-1's P-SEN-1 row into
  `cal_info`, `cal_supply_c`, `cal_power`, `coupler`).
- `SENSOR_VALID` (0095 point 6): bits 0, 1 and 3 follow the record's constants. Bits 2, 5 and 7
  follow P-SEN-6 (0102).
- Conversions with *n* > 1 sets use the set of the `tx_band` entry holding DUC0, the safety core's
  included (0097). Outside every entry, each word converts on its own with the set that gives the
  highest power for it (0095 point 6).
- Values that need the set are refused until it holds them: a management write gets 62, a P2
  register write `NOT_CALIBRATED` (A1.12 item 4; T-A1-64).
- In a measurement build with the flag set (0112), the bias while keyed is P-PWR-5 from the stored
  set, even when the set is incomplete. With no P-PWR-5 it is 0, and unkeyed it is 0.
- Board values (P-PWR-2, P-SEN-2, P-SEN-4, P-PWR-3, P-PWR-4, P-TIM, P-RF-1, P-RF-3 to P-RF-5,
  P-ANT-1) come with the build, from Table P-1 by a spec change, never from the set (0094 (b),
  point 6).

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A1-63, T-A1-75 | statuses and their order | host (model), emulator | yes |
| T-A1-64, T-A3-03 | tags 9 and 10 and `LIMIT_SWR`/`LIMIT_PA_TEMP` before the build holds P-PWR-2; looser limits refused | emulator | yes |
| T-A1-96 | `GET_CONFIG` and `GET_CALIBRATION` with no set | emulator | yes (with build_pwr2 stated right) |
| T-A1-102 (0095) | P-SEN-1 decoding, record filled, `SENSOR_VALID` bits | host (model) | yes |
| T-A1-105 (0106) | the Table P-1 encodings decode; wrong length, zero and duplicate cases 48 | host (model) | yes |
| T-A1-106 (0112) | bias from P-PWR-5 in a measurement build | host (model) | only with a measurement build, and a `hw.trace` of DAC channels 2, 7 and 8 |

## 3. The key sequence and the TX path pins (A3.9a item 4, A3.6, A3.6b, 0088)

**What the firmware must do.**
- At power-on, the RF control pins of [HIS] HIS 85 are at their safe levels within 20 µs of the
  boot stage's first instruction, before any other initialisation (A3.6; 0045).
- While armed and unkeyed, every pin of Table A3-6b keeps its safe level (0088 item 1).
- At a key: bias and chain A first, then the T/R relay and the RX attenuator during TX to their TX
  position, the settle (`t_settle`), SEND, the RF delay (DUC-specific byte 13), then RF.
- At an unkey: RF off, then RF gone, SEND released, the T/R lines back, and the deferred RF-path
  changes applied.
- With CW break-in, SEND and the T/R lines stay in their TX position through the hang delay. A
  drop, standby, fault or session end ends the hang delay at once.
- The TX path check of A3.6b runs whenever no transmission is keyed, armed or not, and pauses from
  just before the first pin leaves its safe level until every pin is back (0088 item 3). A forced
  pin gives `TX_PATH_NOT_BLOCKED`: drop event 13 of Table A3-1, fault code 16 (Table B8-3).
- The bias settle time is part of the key latency, within the bound of B10.5 (0088 item 4).

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A3-06, T-B10-L11 (tb) | the safe state from power-on (20 µs) and after every session end | emulator | yes, already (pass) |
| T-A3-61 (0088) | armed and unkeyed, a forced pin gives `TX_PATH_NOT_BLOCKED` | emulator | yes (pass on the emulator; skip on the model) |
| T-A3-21 (0088) | T/R and RX attenuator before SEND and RF; back only after RF gone; the pin order | needs-radio | yes: `hw.trace`, with pa_dac events for the bias and chain A order |
| T-B10-13 (0088) | SEND only while armed and keyed, before RF, released on every drop, standby and fault | needs-radio | yes: `hw.observe` (the part `hw.trace` pa_dac is emulator-only) |
| T-A3-69 (was E01), T-A3-76 (was E08) | key rule and full sequence order on the emulator | emulator | yes: their keyed halves light up once the image keys |

## 4. Relays and settle (A3.1b, A3.9, A3.9a items 1–3a)

**What the firmware must do.**
- Unkeyed, the RF-path state follows the receive frequency (DDC0). At a key on another `tx_band`
  entry, it switches to the TX state, then waits `t_settle`, then keys.
- After an unkey, no relay moves until RF is gone: forward power below `P_rf_off`, or `t_rf_off`
  after the unkey (P-RF-3). Every wait is bounded by `t_reset_wait` = 2 s; at the bound the radio
  enters `RF_NOT_KEYED` (class 2).
- Keying only after `t_settle` since the last relay change (P-RF-2).
- A bounded wait for a TX request whose edge arrives while relays move or settle: at most
  `t_rf_off` + `t_settle` from the edge.
  - A further TX RF-path change, or the bound, refuses the request, which is not latched.
  - A receive-frequency change alone is deferred.
  - An edge from another source during the wait is refused.
- No return to receive while an edge waits (item 3a): switch straight to the TX state, with one
  `t_settle`.
- While keyed: every new DUC0 frequency is checked before it applies. Another RF-path state (a
  retune to another `tx_band` entry within the ranges included) means unkey first with reason 6;
  out of the ranges, reason 4 with `LIMIT_TX_FREQ`. Alex words and attenuator changes have no
  effect (A3.9; B7).
- ATU tuned states (0103): one per `tx_band` entry and antenna, in RAM only. A3.9's "ATU memory
  recall" has no case of its own in r1.0 (0103 point 5): a retune inside an entry recalls nothing
  and keeps the key.

**Tests.** A3.9a has 13 tests (T-A3-19, -29, -30, -35, -44, -45, -46, -49, -52, -53, -54, -56,
-57), A3.1b two (T-A3-27, -28), and A3.9 four (T-A3-08, -09, -10, -25). All have target
needs-radio, and all run on the model with simulated P-RF-2 and P-RF-3.

| Part | Emulator |
|------|----------|
| relay order against SEND, `t_settle`, guard-time RF gone (`t_rf_off`), bounded wait and refusals | yes: `rf.log` and `hw.observe` times, simulated P-RF-2/3 (T-A3-70, -75, -76, was E02, E07, E08) |
| RF gone by threshold (`P_rf_off`), `RF_NOT_KEYED` at the bound (T-A3-44) | only with a sensor input fixture on the emulator (coverage audit O1); else model and radio |
| the frequency in use after a retune (T-A3-08) | no (receiver not modelled, m3-evidence gap 2) |
| relays that cannot be commanded again before they settle (T-A3-54) | yes, if the emulator models a settle per relay (P-RF-2 second field) |
| a retune inside an entry keeps the key, no recall (T-A3-25 under 0103) | yes, on `rf.log` once the image keys |

## 5. Drive: pa_dac under 0085, 0086 and 0105, and the closed loop

**What the firmware must do.**
- **One drive path (0086).** High Priority byte 345 sets the forward power of every TX source
  (PTT with DUC I&Q, CWX, KEY) through P-PWR-1. Only the tune cycle uses the tune power.
- **Cap at the key (0085).** Once P-PWR-1 is set, at every key and before RF, cap the drive
  commanded at the drive that P-PWR-1 maps to *L* for the band in use. It may be DAC channel 1,
  the sample scale or both, the firmware's choice. For class AM, cap it at the AM bounds of Table
  A3-3.
- **The drive cap before P-PWR-1 (0105 item 4).** In a measurement build, while the stored set
  holds no P-PWR-1, the drive in force is also bounded by the flag's drive cap. It is at most 25 at
  the first setting after a reset, and raised only by a later setting between sessions. Once the
  set holds P-PWR-1, 0085's cap takes over and the drive cap is not applied.
- **`REDUCE` on the drive in force (0086 point 4).**
  - For forward power and supply: lower the drive until the value is back inside its limit. The
    size of each step is the firmware's choice; the reaction times of Table A3-2 bound the result.
  - For SWR above S1 and PA temperature at or above T2: cap the drive at the one mapping to
    `P_swr` or `P_temp` (A3.4a).
  - The drive in force is the lowest of byte 345, the reduced drive and, before P-PWR-1, the drive
    cap. The radio never changes byte 345.
  - A reduction holds over a change of source within one transmission, and lifts as its Table
    A3-2 row says. The fold-back caps hold to the end of the continuous transmission (T-A3-11).
  - The ATU tune carrier is under the same caps and loop: its drive is the lower of the tune power
    and the reduced drive, and a limit unkey ends the cycle (A3.9b item 6).
- **The backstop.** The closed loop of Table A3-2, within its reaction times: `REDUCE`, then
  `UNKEY` 200–210 ms later if forward power is still over the bound.
- The PEP estimate from the digital crest factor of the samples fed to the DUC, at the drive in
  force (A3.4c), where there is no PEP detector. A path without an estimate is refused at the key.

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A3-64 (0085) | with *L* = 5 W and drive 255, no 100 ms window above 5 W plus the P-PWR-3 margin, from the first window | host (model) | in part: the pa_dac code at the key (`hw.trace`) is no higher than the code P-PWR-1 maps *L* to (T-A3-71, was E03); the power itself needs the radio or the model |
| T-B10-48 (0086) | CWX at drive 128 and 255 gives the mapped powers, bounded by *L*; `REDUCE` during CWX lowers it, byte 345 unchanged | host (model) | the codes per source, yes; the `REDUCE` half needs a sensor input fixture |
| T-A3-18, T-A3-37 | tune power before RF and before the first ATU relay; a session limit below the tune power | needs-radio | yes for the order (pa_dac before the first ATU relay); the ATU relays only once P-ATU-1 exists |
| T-A3-11, T-A3-12 | the fold-back caps for SWR and temperature | needs-radio | only with a sensor input fixture (O1) |
| T-A3-32, -33, -39, -40, -41, T-B10-06 | forward-power measurement, PEP and the mean limits, AM | needs-radio | only with a sensor input fixture; the PA's time course is not shown anywhere before the radio (m4-evidence gap 4) |

On the radio day, a keyed test that holds PTT without its own I&Q gets the feed it declares (0113):
quiet for T-A3-02, -08, -14 and -24, zero for T-A3-22 and -57. That is the bench's side, not the
firmware's.

## 6. The freeze rule and 0093 on the radio

- The freeze rule itself is section 1: bit 4, and `NOT_CALIBRATED` on every arm until the set holds
  every unit value and the build every board value and fact. The firmware has nothing further to
  build for it.
- 0093 is no firmware feature. It gates the first key **on the radio** on one of two things:
  - P-SYS-1, the pin states between reset and the boot stage's GPIO init, shown on the board;
  - a mitigation that ON8ST decides.

  It is not a calibration entry and does not change bit 4. The firmware's own part is the 20 µs
  safe state of section 3, already shown on the emulator (T-A3-06, T-B10-L11). The window before
  the boot stage is the hardware's and the vendor bootloader's.
- So fw-m3 can build and test every part of M4 on the model and the emulator without the radio.
  The first key on the radio waits for:
  - the Annex P values (freeze rule);
  - drill F1 (P-SYS-5), for the install;
  - P-SYS-1 (0093).

## 7. Order of work, and the decisions each part follows

A suggested order, each step testable on the emulator before the next:
1. Section 1 (arm, record, `NOT_CALIBRATED`) and section 2 (the calibration set), all
   register-level.
2. Section 3 (the key sequence and the pins), with a simulated set, keying into nothing: SEND, the
   T/R lines, pa_dac order.
3. Section 4 (relays and settle) on `rf.log`.
4. Section 5 (the drive cap at the key, one path), then the closed loop once the emulator can feed
   sensor words.
5. The measurement build switch, its 5-byte flag, the drive cap and the bias from the set (0105,
   0112) last, as it is never a release.

| Part | Follows (all accepted 2026-12-05) |
|------|-----------------------------------|
| 1: arm, bit 4 | B10.2, A1.12 item 3 as 0094 point 6 reads it; 0115 (a): in r1.0 |
| 2: the set, encodings, validity, per-band sets, unit ids only | 0094 (b) and point 6, 0095 with point 6, 0097, 0106 with point 5 |
| 3: pins safe while armed; the check paused for the sequences | 0088 |
| 4: relays and settle; ATU states | A3.9a, 0103 with point 5 |
| 5: cap at the key, one drive path, `REDUCE` on it, the drive cap | 0085, 0086 with point 4, 0105 item 4 |
| 1, 2, 5: measurement build, bias from the set | 0105, 0112 |
| 6: first key on the radio | 0093 |
