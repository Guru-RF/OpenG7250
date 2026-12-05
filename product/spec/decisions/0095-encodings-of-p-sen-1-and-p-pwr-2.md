# 0095 — Encodings of P-SEN-1 and P-PWR-2

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From
  `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md` point D2, on a backlog request relayed by
  the openg7250 session. The proposed encodings are drafted in Annex P, "Proposed encodings
  (0095)", so that g7250ctl and the firmware can build against them.
- Date: 2026-11-30
- Builds on: 0006 (calibration constants in the record), 0035 (Annex P), 0039 (calibration set),
  0060 (the P-RX-2 encoding), 0094 (unit and board values, proposed).
- Question for ON8ST: are the encodings of Annex P "Proposed encodings (0095)" fixed now, before
  the values arrive (yes = (a))? Point 6 was added on 2026-12-01, and its "per band" bullet
  later that day, after 0095 went on the list.

## Context

Table M-5 says the encoding of a calibration entry "is fixed in Table P-1 when the parameter is
set from measurements". Only P-RX-2 has one (0060). When the values arrive in mid-December,
`SET_CALIBRATION` cannot carry them, and the firmware, g7250ctl and the reference model cannot
be built against them, until a spec change has fixed each encoding. A1.12 item 1 also refuses "a
value that does not decode", which needs an encoding to check against.

## Decision (proposed default, (a))

1. The encodings of P-SEN-1 and P-PWR-2 are fixed now, as Annex P "Proposed encodings (0095)"
   gives them, in the units of B8.6, MSB first (B2.5).
2. P-SEN-1 copies the record fields of B4.8 (`cal_info`, `cal_supply_c`, `cal_power`, `coupler`),
   so the record is filled from the set unchanged. It adds the detector kind, which selects the
   row of Table A3-3.
3. P-PWR-2 is one value with every limit value in a fixed order. Under 0094 (b) it is a board
   value, used by the build and the reference model. Under 0094 (a), each of its fields is a
   calibration entry of its own, with ids `P-PWR-2.S1` and so on, so that "S2 and T3" (0074)
   can be judged one by one.
4. A value whose length is not the length its encoding gives gets status 48 (A1.12 item 1).
5. The values themselves stay pending; only the form is fixed.
6. **Validity on P-SEN-1 alone** (added 2026-12-01, before acceptance, on a firmware review
   question relayed by the openg7250 session). A `SENSOR_VALID` bit is held clear for want of
   calibration only until its own conversion is held, not until the rest of the set is:
   - bits 0 and 1 (forward and reverse power) and bit 3 (supply voltage) follow the record: each
     is valid from the session whose record carries its constants (`cal_info` bits 1, 2 and 4,
     B4.7), so a valid P-SEN-1 alone makes bits 0 and 1 valid, and bit 3 too when "filled" bit 3
     is set. A host converting the raw words with the record and the firmware's validity then
     agree, which is what 0097 asks of the values;
   - bits 2 and 5 and `SENSOR_VALID` bit 7 (PA temperature, PA current) need a conversion that
     no Annex P entry defines yet, so they stay invalid (0102 proposes P-SEN-6);
   - P-SEN-2 (read rates, response and detection times) is no calibration of a value: it
     bounds the limits' reaction times (Table A3-2), not validity. The record row `telemetry`
     named it beside P-SEN-1; that citation goes;
   - **per band** (added 2026-12-01, before acceptance, on fw's review of prep/all2): with *n* > 1
     (`cal_info` bit 0 set), the firmware converts the forward, reverse and exciter words with set
     *i* of the `tx_band` entry that holds the DUC0 frequency in force, as B9.3 has the host do.
     For the safety core this holds as well (0097). While DUC0 lies outside every entry (only
     unkeyed, A3.1a), it converts each word on its own with the set that gives the highest power
     for that word (forward and reverse may take different sets), so the
     "RF while not keyed" check (P-SEN-3) keeps a conservative reading. Validity does not depend
     on the band: Table P-2 holds all *n* sets or none, so bits 0 and 1 are valid on every band
     at once.

## Alternatives considered

- (b) Fix each encoding when its value is set, as Table M-5 says now. The tools then wait for
  the spec change after the measurements.

## Cost

- A later change of form, if the measurements need one, is a spec change like any other.

## Consequences

- Spec Annex P (the proposed encodings, then moved into Table P-1 on acceptance), Table M-5
  note, record field `telemetry` (0x1F, point 6).
- Tests: a P-SEN-1 value of the wrong length gets 48; a valid one fills `cal_info`,
  `cal_supply_c`, `cal_power` and `coupler` in the record of the next session, and in that
  session sets `SENSOR_VALID` bits 0, 1 and 3 with bits 2, 5 and 7 clear; with "filled" bit 3
  clear, bit 3 stays clear (point 6).

## Sources

- Spec A1.12, B2.5, B4.7, B4.8, B4.9, B8.6, B9.3, Table A3-2, Table B8-2 `SENSOR_VALID`, Table A3-3, Annex M Table M-5, Annex P; decisions
  0006, 0035, 0039, 0060, 0074; 0094, 0097, 0102 (proposed).
