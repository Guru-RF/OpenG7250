# 0095 — Encodings of P-SEN-1 and P-PWR-2

- Status: proposed (2026-11-30), not accepted. From
  `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md` point D2, on a backlog request relayed by
  the openg7250 session. The proposed encodings are drafted in Annex P, "Proposed encodings
  (0095)", so that g7250ctl and the firmware can build against them.
- Date: 2026-11-30
- Builds on: 0006 (calibration constants in the record), 0035 (Annex P), 0039 (calibration set),
  0060 (the P-RX-2 encoding), 0094 (unit and board values, proposed).
- Question for ON8ST: are the encodings of Annex P "Proposed encodings (0095)" fixed now, before
  the values arrive (yes = (a))?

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

## Alternatives considered

- (b) Fix each encoding when its value is set, as Table M-5 says now. The tools then wait for
  the spec change after the measurements.

## Cost

- A later change of form, if the measurements need one, is a spec change like any other.

## Consequences

- Spec Annex P (the proposed encodings, then moved into Table P-1 on acceptance), Table M-5
  note.
- Tests: a P-SEN-1 value of the wrong length gets 48; a valid one fills `cal_info`,
  `cal_supply_c`, `cal_power` and `coupler` in the record of the next session.

## Sources

- Spec A1.12, B2.5, B4.8, B4.9, B8.6, B9.3, Table A3-3, Annex M Table M-5, Annex P; decisions
  0006, 0035, 0039, 0060, 0074; 0094 (proposed).
