# M4 on the firmware side: the TX enable path (for fw-m3)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. Changes nothing normative. Written for fw-m3, who has not started
  M4; fw's note says none of the TX enable path is on fw/v2-m1 yet. Product side only: what the
  spec asks of the firmware, and which tests judge it. It says nothing about how fw/v2-m1 is
  built.
- Sources:
  - spec/draft 15794cf: A1.12, A3.1a, A3.1b, A3.4, A3.4a, A3.4c, A3.6, A3.6b, A3.9, A3.9a, B10.2,
    B10.5, B10.8, Table A3-2, Annex P (freeze rule), Table B8-3;
  - decisions 0085, 0086, 0088, 0093, 0094, 0095, 0105 and 0112, all proposed;
  - the catalogue in the tb tree (targets, from spec/draft 2fc2667);
  - `analysis/m4-evidence.md` and `analysis/coverage-audit-m1-m5.md` (what the emulator judges, and
    the emulator tests proposed there).
- "Emulator" below is the RE-side emulator, which runs the firmware image as a black box (0034). Its
  fixtures, as the tb runs use them: `hw.observe` and `hw.trace` (pin levels and DAC writes with
  times), `rf.log` (relay writes), `key.log`, and a full simulated calibration set. "Model" is the
  product-side reference model.
- Several parts rest on proposed decisions. Where one is answered other than its default, that part
  changes; section 7 lists them.

## 1. Arm, record `tx` and the freeze rule

**What the firmware must do.**
- B10.2 items 1–5: push `TX_ARM_TOKEN` at session start and on every change; accept `TX_ARM` =
  token XOR `ARM_MAGIC` only when every condition of item 3 holds; on refusal, carry the first
  reason in the order of item 3 (`BAD_TOKEN`, `NOT_RUNNING`, … `TX_NOT_IMPLEMENTED`,
  `NOT_CALIBRATED`).
- Confirm by pushing `TX_ARM_STATE` armed with a new generation, and key only on a 0→1 edge that
  arrives after it.
- Tokens: never 0, 0xFFFFFFFF or `ARM_MAGIC`, and different across resets through the boot counter
  in the store. A build without the store keeps `tx` bit 4 = 0.
- Arm acceptance and `UPDATE_BEGIN` are one atomic decision (A1.8; 0022 §61).
- Record `tx`: bits 0–3 = 1 in r1.0. Bit 4 = 1 exactly when the stored set holds every parameter
  of the freeze rule (A1.12 item 3; Annex P). The record is constant within a session, so bit 4
  changes only at the next session (B4.7).
- Measurement build (0105, proposed): the one exception to `NOT_CALIBRATED`, while the measurement
  flag is set. It needs a build switch, the command `SET_MEASUREMENT_FLAG` 0x0070, the cap, and
  the provisional limits. A release answers the command with 16.

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-B10-03 | each arm precondition rejects with its reason | emulator | yes, already |
| T-B4-18 | `tx` bits 0–3 = 1, bit 4 = 0 without a set; `NOT_CALIBRATED` (12), not 11 | emulator | yes |
| T-B10-41, -42, T-B10-L01 (tb) | TX frozen: no arm, DUC I&Q discarded, the record | emulator | yes (pass, locked) |
| T-B10-02, -04, -05, -20 | the arm value, the edge after confirmation, stale tokens, a repeated arm | needs-radio | yes, with a simulated set: register answers only, no RF (the model judges them today) |
| T-B8-17 | tokens differ across `RESTART`, watchdog reset and power cycle | host (model) | yes, if the emulator can power-cycle with the store kept |
| T-A1-63 | `SET_CALIBRATION` statuses 57, 50, 58, 48; a complete set sets bit 4 from the next session | host (model) | yes |
| T-A1-104 (0105, `applied/all`) | release answers 16; measurement build arms with the flag only; cap | — (new) | the release half yes; the measurement half needs a measurement build of the image |

## 2. The calibration set at run time (A1.12, 0095, 0112)

**What the firmware must do.**
- Validate a `SET_CALIBRATION` as a whole: an unknown id, a value that does not decode or breaks
  its table's rules, or one beyond the rating gets 48 and changes nothing. It is refused with 57 in
  a session, 50 while armed or keyed, and 58 during an update.
- Store the set with a check value in the store of A1.8, kept by `FACTORY_RESET` and by updates.
  Log every write.
- Fill the record from the set, unchanged, at the next session (Table P-2 into `cal_info`,
  `cal_supply_c`, `cal_power`, `coupler`).
- `SENSOR_VALID` (0095 point 6): bits 0, 1 and 3 follow the record's constants; bits 2, 5 and 7
  stay invalid until P-SEN-6 (0102).
- Conversions with *n* > 1 sets use the set of the `tx_band` entry holding DUC0, the safety core's
  included (0097). Outside every entry, use the set that gives the highest power.
- Values that need the set are refused until it holds them: a management write gets 62, a P2
  register write `NOT_CALIBRATED` (A1.12 item 4; T-A1-64).
- In a measurement build with the flag set (0112), the bias while keyed is P-PWR-5 from the stored
  set, even when the set is incomplete; with none it is 0, and unkeyed it is 0.
- Under 0094 (b), board values (P-PWR-2, P-SEN-2, P-SEN-4, P-PWR-3, P-PWR-4, P-TIM) come with the
  build, not the set. Bit 4 then needs both: the unit values in the set and the board values in the
  build.

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A1-63, T-A1-75 | statuses and their order | host (model), emulator | yes |
| T-A1-64, T-A3-03 | tags 9 and 10 and `LIMIT_SWR`/`LIMIT_PA_TEMP` before P-PWR-2; looser limits refused | emulator | yes |
| T-A1-96 | `GET_CONFIG` and `GET_CALIBRATION` with no set | emulator | yes |
| T-A1-102 (0095) | P-SEN-1 decoding, record filled, `SENSOR_VALID` bits | — (new) | yes |
| T-A1-105 (0106) | the Table P-4 encodings decode; wrong length 48 | — (new) | yes |
| T-A1-106 (0112) | bias from P-PWR-5 in a measurement build | — (new) | only with a measurement build, and a `hw.trace` of DAC channels 2, 7 and 8 |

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
  pin gives `TX_PATH_NOT_BLOCKED` (Table A3-2, row 13).
- The bias settle time is part of the key latency, within the bound of B10.5 (0088 item 4).

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A3-06, T-B10-L11 (tb) | the safe state from power-on (20 µs) and after every session end | emulator | yes, already (pass) |
| T-A3-61 (0088) | armed and unkeyed, a forced pin gives `TX_PATH_NOT_BLOCKED` | emulator | yes (pass on the emulator; skip on the model) |
| T-A3-21 (0088) | T/R and RX attenuator before SEND and RF; back only after RF gone; the pin order | needs-radio | yes: `hw.trace`, with pa_dac events for the bias and chain A order |
| T-B10-13 (0088) | SEND only while armed and keyed, before RF, released on every drop, standby and fault | needs-radio | yes: `hw.observe` (the part `hw.trace` pa_dac is emulator-only) |
| T-A3-E01, T-A3-E08 (proposed, coverage audit) | key rule and full sequence order on the emulator | — | proposed |

## 4. Relays and settle (A3.1b, A3.9, A3.9a items 1–3a)

**What the firmware must do.**
- Unkeyed, the RF-path state follows the receive frequency (DDC0). At a key on another `tx_band`
  entry, it switches to the TX state, then waits `t_settle`, then keys.
- After an unkey, no relay moves until RF is gone: forward power below `P_rf_off`, or `t_rf_off`
  after the unkey (P-RF-3). Every wait is bounded by `t_reset_wait` = 2 s; at the bound the radio
  enters `RF_NOT_KEYED` (class 2).
- Keying only after `t_settle` since the last relay change (P-RF-2).
- A bounded wait for a TX request whose edge arrives while relays move or settle: at most
  `t_rf_off` + `t_settle` from the edge. A further TX RF-path change, or the bound, refuses the
  request, which is not latched. A receive-frequency change alone is deferred. An edge from
  another source during the wait is refused.
- No return to receive while an edge waits (item 3a): switch straight to the TX state, with one
  `t_settle`.
- While keyed: every new DUC0 frequency is checked before it applies. Another state, or out of
  range, means unkey first (reason 6, or 4 with `LIMIT_TX_FREQ`). Alex words and attenuator
  changes have no effect (A3.9; B7).

**Tests.** A3.9a has 13 tests (T-A3-19, -29, -30, -35, -44, -45, -46, -49, -52, -53, -54, -56,
-57), A3.1b two (T-A3-27, -28), and A3.9 four (T-A3-08, -09, -10, -25). All have target
needs-radio, and all run on the model with simulated P-RF-2 and P-RF-3.

| Part | Emulator |
|------|----------|
| relay order against SEND, `t_settle`, guard-time RF gone (`t_rf_off`), bounded wait and refusals | yes: `rf.log` and `hw.observe` times, simulated P-RF-2/3 (proposed T-A3-E02, -E07, -E08) |
| RF gone by threshold (`P_rf_off`), `RF_NOT_KEYED` at the bound (T-A3-44) | only with a sensor input fixture on the emulator (coverage audit O1); else model and radio |
| the frequency in use after a retune (T-A3-08) | no (receiver not modelled, m3-evidence gap 2) |
| relays that cannot be commanded again before they settle (T-A3-54) | yes, if the emulator models a settle per relay (P-RF-2 second field) |

## 5. Drive: pa_dac under 0085 and 0086, and the closed loop

**What the firmware must do.**
- **One drive path (0086).** High Priority byte 345 sets the forward power of every TX source
  (PTT with DUC I&Q, CWX, KEY) through P-PWR-1. Only the tune cycle uses the tune power.
- **Cap at the key (0085).** Once P-PWR-1 is set, at every key and before RF, cap the drive
  commanded (DAC channel 1, or the sample scale, or both, the firmware's choice) at the drive that
  P-PWR-1 maps to *L* for the band in use. For class AM, cap it at the AM bounds of Table A3-3. In
  a measurement build before P-PWR-1, 10 % of full scale (0105).
- **`REDUCE` on the drive in force (0086 point 4).**
  - For forward power and supply: lower the drive until the value is back inside its limit.
  - For SWR above S1 and PA temperature above T2: cap the drive at the one mapping to `P_swr` or
    `P_temp` (A3.4a).
  - The drive in force is the lower of byte 345 and the reduced drive. The radio never changes
    byte 345.
  - A reduction holds over a change of source within one transmission, and lifts as its Table
    A3-2 row says. The fold-back caps hold to the end of the continuous transmission (T-A3-11).
- **The backstop.** The closed loop of Table A3-2, within its reaction times: `REDUCE`, then
  `UNKEY` 200–210 ms later if forward power is still over the bound.
- The PEP estimate from the digital crest factor of the samples fed to the DUC, at the drive in
  force (A3.4c), where there is no PEP detector.

**Tests.**

| Test | Judges | Target | Emulator |
|------|--------|--------|----------|
| T-A3-64 (0085, `applied/all`) | with *L* = 5 W and drive 255, no 100 ms window above 5 W plus the P-PWR-3 margin, from the first window | — (new, model) | in part: the pa_dac code at the key (`hw.trace`) is no higher than the code P-PWR-1 maps *L* to (proposed T-A3-E03); the power itself needs the radio or the model |
| T-B10-48 (0086, `applied/all`) | CWX at drive 128 and 255 gives the mapped powers, bounded by *L*; `REDUCE` during CWX lowers it, byte 345 unchanged | — (new, model) | the codes per source, yes; the `REDUCE` half needs a sensor input fixture |
| T-A3-18, T-A3-37 | tune power before RF and before the first ATU relay; a session limit below the tune power | needs-radio | yes for the order (pa_dac before the first ATU relay); the ATU relays only once P-ATU-1 exists |
| T-A3-11, T-A3-12 | the fold-back caps for SWR and temperature | needs-radio | only with a sensor input fixture (O1) |
| T-A3-32, -33, -39, -40, -41, T-B10-06 | forward-power measurement, PEP and the mean limits, AM | needs-radio | only with a sensor input fixture; the PA's time course is not shown anywhere before the radio (m4-evidence gap 4) |

## 6. The freeze rule and 0093 on the radio

- The freeze rule itself is section 1: bit 4, and `NOT_CALIBRATED` on every arm until the set
  (and, under 0094 (b), the build) holds every parameter. The firmware has nothing further to
  build for it.
- 0093 (proposed) is no firmware feature. It gates the first key **on the radio** on P-SYS-1, the
  pin states between reset and the boot stage's GPIO init, shown on the board, or on a mitigation
  that ON8ST decides. It is not a calibration entry and does not change bit 4. The firmware's own
  part is the 20 µs safe state of section 3, already shown on the emulator (T-A3-06, T-B10-L11).
  The window before the boot stage is the hardware's and the vendor bootloader's.
- So fw-m3 can build and test every part of M4 on the model and the emulator without the radio.
  The first key on the radio waits for the Annex P values (freeze rule), drill F1 (P-SYS-5) for the
  install, and P-SYS-1 (0093).

## 7. Order of work, and what depends on proposed decisions

A suggested order, each step testable on the emulator before the next:
1. Section 1 (arm, record, `NOT_CALIBRATED`) and section 2 (the calibration set), all
   register-level.
2. Section 3 (the key sequence and the pins), with a simulated set, keying into nothing: SEND, the
   T/R lines, pa_dac order.
3. Section 4 (relays and settle) on `rf.log`.
4. Section 5 (the drive cap at the key, one path), then the closed loop once the emulator can feed
   sensor words.
5. The measurement build switch (0105, 0112) last, as it is never a release.

| Part | Rests on | If answered otherwise |
|------|----------|-----------------------|
| 3: pins safe while armed; the check paused for the sequences | 0088 (a) | (b): the arm opens the TX path pins, and T-A3-61 changes |
| 5: cap at the key | 0085 (a) | (b): only the closed loop bounds power; T-A3-64 falls away |
| 5: one drive path, `REDUCE` on it | 0086 (a), point 4 | (b): the keyer at a fixed power; the drive acts on DUC I&Q only |
| 2: P-SEN-1 encoding and validity, per-band sets | 0095 (a), point 6 | the decoding and `SENSOR_VALID` rules follow the new text |
| 2: board values in the build | 0094 (b) | (a): every value in the set, bit 4 from the set alone |
| 1, 2: measurement build, bias from the set | 0105 (a), 0112 (a) | no keyed calibration on the radio under 0105 (b); bias by a command (0112 (b)) or built in (0112 (c)) |
| 6: first key on the radio | 0093 (a) | no gate; the first key waits only for the freeze rule |
