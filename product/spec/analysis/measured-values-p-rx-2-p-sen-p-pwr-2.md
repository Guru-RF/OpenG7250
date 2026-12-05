# Where the measured values land: P-RX-2, P-SEN, P-PWR-2

- Status: analysis, 2026-11-30. Input to decisions; changes nothing normative by itself. The
  points in section 3 end with a proposal for ON8ST's decision; none is accepted yet.
- Scope: the values expected from the radio in mid-December 2026: P-RX-2 (the FPGA
  configuration frame), group P-SEN (P-SEN-1 to P-SEN-5) and P-PWR-2 (limit values). For each:
  where it lands in the spec, and what the text says until it is set.
- Sources: the spec at `spec/draft` 7ba936d (Annex P, A1.12, A3.4, A3.4c, Table A3-2, B4.8,
  B6.1, B8, B9, Annex M Tables M-3 and M-5, part C) and the decisions it cites. Companion:
  `analysis/m4-transmit-m3-safety-open-points.md` (backlog item 1).

## 1. How a measured value enters

- A value measured on a unit goes into that unit's **calibration set** (Annex P, intro; A1.12),
  written with `SET_CALIBRATION` (authenticated; refused with 57 during a P2 session, 50 while
  armed or keyed, 58 during an update). The set is validated as a whole: an unknown id, a value
  that does not decode or one beyond the hardware rating gets 48 and changes nothing (A1.12
  item 1).
- Each entry is a parameter id of Table P-1 and a value "whose encoding is fixed in Table P-1
  when the parameter is set from measurements" (Table M-5). **Only P-RX-2 has an encoding today**
  (Table P-1, P-RX-2 row; 0060).
- "Fixing the encoding or a default of a value is a spec change, made in this table" (Annex
  P, intro).
- Record `tx` bit 4 becomes 1 when the stored set holds every parameter of the freeze rule
  (A1.12 item 3). A host sees it from its next session on, because the record is constant
  within a session (B4.7).

## 2. Per value: where it lands, and what holds until then

| Value | Where it lands | Until it is set |
|---|---|---|
| **P-RX-2** FPGA configuration frame (per unit, 0060) | B6.1: DDC0 offered, record `streams` bit 0 = 1; the offered rates are those with a captured frame (Annex P, "P-RX-2 route"); B6.7; the frame written only in the A3.6 safe state; part of the freeze rule. Counts as set only after T-B6-28 on that unit. Encoding: Table P-1 (flags, tuning-word offset, two u32 words, then per rate: rate index, byte 0, bytes 9–18). | DDC0 not offered: `streams` bit 0 = 0, a DDC0 enable gets `STREAM_STATUS` reason 2, no DDC0 packet (B6.1; T-B6-27); no configuration frame written outside the safe state; TX locked (`NOT_CALIBRATED`). Once set, RX still depends on P-RF-1 and P-RF-5: weak or silent DDC0 is possible and not an error (Annex P, intro). |
| **P-SEN-1** detector laws and calibration, PEP or average detector, coupler position (per unit) | Record `cal_info` bits 0–4, [15:8], *N*; `cal_supply_c`; `cal_power[0..15]` (B4.8, B9.3); record `coupler` (B4.9); `SENSOR_VALID` and the engineering-unit registers (B8, B9.5); the row of Table A3-3 that applies (detector kind); the PEP estimate (A3.4c); the "RF while not keyed" check can run (P-SEN-3 row). | `cal_info` bits 0–4 = 0, raw status words still filled (B9.3); `coupler` = 0; forward and reflected power reported as 0 with `SENSOR_VALID` clear; TX locked. |
| **P-SEN-2** sensor read rates, response, detection time | Table A3-2 reaction times (end to end), "Sensor plausibility" detection; record `tlm_desc`, `tlm_rates` (B4.9, B9.4). | Sensors read but not used for limits (TX disabled); B9.4 rates are placeholders. |
| **P-SEN-3** "RF while not keyed": threshold, `t_blank`, shortest CW gap | Table A3-2 last row; A3.9a items 1a and 6 (threshold ≤ `P_rf_off`, `t_blank` < `t_reset_wait`). | Check not available, one more reason TX stays locked. |
| **P-SEN-4** PA temperature filter time constant | Table A3-2 PA temperature row; A3.4a. | Not applicable while TX is disabled. |
| **P-SEN-5** receive level in dBm | Part C `RX_SENSORS` (level 2 only, after G6). | Level reported uncalibrated, relative to full scale. Note: as a member of group P-SEN it is in the freeze rule (see D3). |
| **P-PWR-2** S1, S2, `P_min`; T1–T4 and hysteresis; under-voltage `REDUCE` and `UNKEY` values; `P_swr`, `P_temp`; `P_ssb_mean`; maximum power at 50 MHz | Table A3-2 (SWR, PA temperature, supply rows); A3.4a fold-back caps; Table A3-3 (`P_ssb_mean`); A3.5 "condition gone" for `PA_OVERTEMP`; B4.8 `tx_band` 50 MHz entry and the C-3 check (0079); `GET_CONFIG` tags 9 and 10 appear once the set holds S2 and T3 (0074); C-3 writes of tags 9 and 10 and P2 writes of `LIMIT_SWR`, `LIMIT_PA_TEMP` accepted (T-A1-64). | TX locked; tags 9 and 10 absent from `GET_CONFIG` and refused with 62; `LIMIT_SWR` and `LIMIT_PA_TEMP` refused with `NOT_CALIBRATED`; 50 MHz 0 W in the record and in C-3; supply starting values 13.8 V ±15 % ([G7250-MAN]); `P_ssb_mean` starting value 25 W; while C-3 is lost, the lost state cannot end (A1.6 "Lost"). |

Tests: until the transmit parameters are set, the keying tests against the radio check only
that the arm, the ATU tune and an antenna set are refused (Annex P, "Tests"). Against the
reference model every test runs with simulated values (0019).

## 3. Points for ON8ST's decision

### D1 — Which values are per unit, and is a built-in limit "writable"?

**Text.** A3.4 rule 1: the built-in value is "firmware, HIS-12; never writable"; A1.6 C-3:
"built-in limits ... MUST NOT be writable, over any channel". Yet S2 and T3 (P-PWR-2) arrive
through `SET_CALIBRATION` (0074; Table M-3 note; T-A1-64, T-A1-87, T-A1-96), and the freeze rule
asks the calibration set to hold every parameter of groups P-SEN and P-PWR, P-SEN-2 and P-SEN-4
included (A1.12 item 3). 0079 calls the 50 MHz maximum power "a firmware value, not a calibration
entry", although it is listed in P-PWR-2.

**Gap.** Two kinds of value are mixed: values that differ per unit (detector constants, the
configuration frame, bias) and board or design values (thresholds, filter time constant, reaction
times, the 50 MHz rating). The text does not say which is which, and an authenticated host can
then write a "built-in" limit through the calibration set, within a rating ceiling the text does
not define.

**Proposal (b), recommended.** Table P-1 marks each entry **unit** or **board**.
- Unit values (P-RX-2, P-SEN-1, P-SEN-3 threshold if leakage differs per unit, P-SEN-5,
  P-PWR-1, P-PWR-5, P-ATU-1, P-RF-2 if it differs per unit) go into the calibration set.
- Board values (P-SEN-2, P-SEN-4, P-PWR-2, P-PWR-3, P-PWR-4, P-TIM) are fixed in Table P-1 by
  a spec change, from the measured unit with a margin, and built into the firmware. They are
  never written over the network, which keeps "never writable" true.
- A1.12 item 3: `tx` bit 4 = 1 when the stored set holds every unit value of the freeze rule
  *and* the build holds every board value.
- 0074's condition "once the calibration set holds S2 and T3" becomes "once the build holds
  S2 and T3".

**Alternative (a).** Keep everything in the calibration set, as now. Then the text must add:
the built-in tier of a limit is the calibration set's value, never beyond a rating ceiling
fixed in the firmware per value (the "hardware rating" of A1.12 item 1, which then needs a
table). Also, "never writable" in A3.4 rule 1 and C-3 must read "writable only as calibration".

**Change.** Annex P intro and Table P-1 (a column), A1.12 item 3, A3.4 rule 1, C-3, 0074's
text in Table M-1 and M-3 notes; T-A1-64 and T-A1-96 reworded.

### D2 — Fix the encodings before the values arrive

**Text.** Table M-5: the encoding is fixed "when the parameter is set". Only P-RX-2 has one.

**Gap.** When the values arrive in mid-December, `SET_CALIBRATION` cannot carry them, and
fw, g7250ctl and the reference model cannot be built against them, until a spec change has
first fixed each encoding. A1.12 also validates "a value that does not decode", which needs an
encoding to check against.

**Proposal.** Fix the encodings now, in Table P-1, in the units of B8.6, MSB first (B2.5):
- **P-SEN-1** (unit): detector kind (u8: 0 mean only, 1 PEP without envelope samples, 2 PEP and
  envelope samples, the rows of Table A3-3); coupler (u8, the B4.9 values 1 or 2); *N* (u16);
  supply *c* (u32, 10⁻⁶); the number of power-constant sets (u8: 1 or `tx_band_count`); then per
  set six u32 in 10⁻⁶ (forward, reverse and exciter *c1*, *c2*). These are the record fields
  of B4.8, so the record is filled from the set unchanged.
- **P-PWR-2** (board under D1 (b); unit under (a)): S1, S2 (u32, 1000 × SWR); `P_min`, `P_swr`,
  `P_temp`, `P_ssb_mean`, the 50 MHz maximum (u32, mW); T1–T4 and the temperature hysteresis
  (i32, m°C); the under-voltage `REDUCE` and `UNKEY` values and the over-voltage value (u32, mV).
  Under (a), each of these is its own id (`P-PWR-2.S2` …), so that 0074's "S2 and T3" can be
  judged one by one.
- P-SEN-2, -3, -4: the same units (ms, mW, m°C), in the form D1 chooses.
- P-SEN-5 is left for level 2 (G6).

**Change.** Table P-1 (an encoding per row), Table M-5 note; tests for decoding (a value of
the wrong length gets 48).

### D3 — The freeze rule names P-SEN-5, which does not concern transmit

**Text.** Annex P, freeze rule: "every parameter of groups P-RF, P-PWR, P-SEN and P-TIM". P-SEN-5
is the receive level in dBm for level 2's `RX_SENSORS` (part C; G6).

**Gap.** Transmit then waits for a receive calibration that level 1 does not use.

**Proposal.** The freeze rule names P-SEN-1 to P-SEN-4. P-SEN-5 stays pending for level 2.
(P-RF-4 stays in: it holds the RX attenuation during TX. P-RF-5, the RX default state, also
holds the front end's state at power-on, so it stays in as well.)

**Change.** Annex P, freeze rule; A1.12 item 3 follows.

### D4 — One calibration for the safety core and the host

**Text.** B9.3: "The safety core uses its own calibrated values, not these words through the
host formula; host display and firmware limits can differ where the formula does not fit
exactly".

**Gap.** If the safety core has a calibration of its own, P-SEN-1 must hold two calibrations,
and the spec does not say what the second one looks like.

**Proposal.** The safety core uses the same P-SEN-1 constants through the [P2] Appendix A
formula. Only if the measurements show the formula off by more than the margin of P-PWR-3 does
P-SEN-1 gain a per-band table of points (raw word to mW) for the safety core. That is decided
then, with the data.

**Change.** B9.3 (one sentence), the P-SEN-1 row.

### D5 — The 50 MHz entry when P-PWR-2 arrives

Item 1 point T4 covers the AM field. In addition: a persistent C-3 limit of 0 W written for
50 MHz before P-PWR-2 stays in force after a build with the real value (0079, "Cost"). This is
accepted text and needs no decision; it goes into the r1.0 release notes as a host note.
