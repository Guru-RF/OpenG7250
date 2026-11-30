# 0106 — Encodings of the other Annex P values

- Status: proposed (2026-11-30), not accepted. On a g7250ctl request (CALIBRATION.md, ctl/main
  0541aaf), relayed by the openg7250 session. Drafted in Annex P, "Proposed encodings (0106)",
  Table P-4.
- Date: 2026-11-30
- Builds on: 0035 (Annex P), 0039 (calibration set), 0060 (P-RX-2), 0095 (P-SEN-1, P-PWR-2,
  proposed), 0094 (unit and board values, proposed), 0098 (sensor kinds, proposed).
- Question for ON8ST: are the encodings of Table P-4 fixed now, and the rest left until the HIS
  gives their form (yes = (a))?

## Context

Table M-5 fixes an encoding "when the parameter is set from measurements". Only P-RX-2 has one;
0095 proposes P-SEN-1 and P-PWR-2. ctl's CALIBRATION.md and the firmware need the form of every
value they will write or read before the measurements, as 0095 argued for those two.

## Decision (proposed default, (a))

1. The encodings of Table P-4 are fixed now: P-RF-2, P-RF-3, P-PWR-1, P-PWR-3, P-PWR-4, P-PWR-5,
   P-SEN-2, P-SEN-3, P-SEN-4, P-SEN-5, P-TIM-1, P-TIM-2. The rules of 0095 apply (MSB first, the
   units of B8.6 or the unit named, a wrong length or a broken rule gets 48).
2. Left open until the HIS gives their form: P-RF-1, P-RF-4, P-RF-5 (HIS-07), P-ANT-1 (HIS-06),
   P-ATU-1 (HIS-08).
3. No encoding for the entries that are facts, drill results or build values: P-RX-1, P-TX-1,
   P-NET-1 to P-NET-3, P-SYS-1 to P-SYS-10, P-L2-1 to P-L2-3.
4. Under 0094 (b) a board value is fixed in the build, and its encoding serves the reference
   model and the build; under 0094 (a) every value here is a calibration entry.

## Alternatives considered

- (b) One decision per group (P-RF, P-PWR, P-SEN, P-TIM), so that ON8ST can accept them apart.
  The forms are small and alike, so one decision is proposed; ON8ST can still accept part of it.

## Cost

- A later change of form, if the measurements need one, is a spec change.

## Consequences

- Spec Annex P (Table P-4, then moved into Table P-1 on acceptance); Table M-5 note.
- Tests: each encoding decodes on the reference model; a wrong length gets 48.

## Sources

- Spec A1.12, B2.5, B8.6, B10.5, Table A3-2, Table A3-3, Annex M Table M-5, Annex P; decisions
  0035, 0039, 0060; 0094, 0095, 0098 (proposed).
