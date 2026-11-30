# 0094 — Unit values and board values in Annex P

- Status: proposed (2026-11-30), not accepted. From
  `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md` point D1, on a backlog request relayed by
  the openg7250 session.
- Date: 2026-11-30
- Builds on: 0035 (Annex P, freeze rule), 0039 (calibration set), 0074 (tags 9 and 10 once the
  set holds S2 and T3), 0079 (the 50 MHz rating is a firmware value), 0022 §31 (built-in limits
  never writable).
- Question for ON8ST: does Table P-1 mark each value as unit or board, with board values fixed
  in the spec and the build and never written over the network (yes = (b))?

## Context

A3.4 rule 1 says the built-in value is "firmware, HIS-12; never writable", and A1.6 C-3 says
"built-in limits ... MUST NOT be writable, over any channel". Yet S2 and T3 (P-PWR-2) arrive
through `SET_CALIBRATION` (0074; Table M-3 note; T-A1-64, T-A1-87, T-A1-96). The freeze rule also
asks the calibration set to hold every parameter of groups P-SEN and P-PWR, including P-SEN-2 and
P-SEN-4, which are design values (A1.12 item 3). 0079 calls the 50 MHz maximum power "a firmware
value, not a calibration entry", although it is listed in P-PWR-2.

Two kinds of value are mixed: values that differ per unit (detector constants, the
configuration frame, bias) and board or design values (thresholds, filter time constant,
reaction times, the 50 MHz rating). An authenticated host can then write a "built-in" limit
through the calibration set, within a rating ceiling the text does not define.

## Decision (proposed default, (b))

1. Table P-1 gains a column, **unit** or **board**.
2. Unit values go into the calibration set (A1.12): P-RX-2, P-SEN-1, P-SEN-5, P-PWR-1, P-PWR-5,
   P-ATU-1, and P-SEN-3 and P-RF-2 where the measurements show they differ per unit.
3. Board values are fixed in Table P-1 by a spec change and built into the firmware: P-SEN-2,
   P-SEN-4, P-PWR-2, P-PWR-3, P-PWR-4, P-TIM. They come from the measured unit with a margin,
   and are never written over the network, so "never writable" stays true.
4. A1.12 item 3: `tx` bit 4 = 1 when the stored set holds every unit value of the freeze rule,
   and the build holds every board value.
5. 0074's condition "once the calibration set holds S2 and T3" becomes "once the build holds
   S2 and T3".

## Alternatives considered

- (a) Keep every value in the calibration set, as now. Then the text must add that the
  built-in tier of a limit is the calibration set's value, never beyond a rating ceiling fixed
  in the firmware per value (the "hardware rating" of A1.12 item 1, which then needs a table).
  "Never writable" in A3.4 rule 1 and C-3 must then read "writable only as calibration".

## Cost

- A firmware build per change of a board value; the first build with P-PWR-2 follows the
  mid-December measurements.
- Under (a): a ceiling table in the firmware, and an authenticated write path to limit values.

## Consequences

- Spec Annex P intro and Table P-1 (a column), A1.12 item 3, A3.4 rule 1, A1.6 C-3, the Table M-1
  and M-3 notes of 0074; T-A1-64 and T-A1-96 reworded.
- 0095's P-PWR-2 encoding is then used by the build and the reference model, not by
  `SET_CALIBRATION`.

## Sources

- Spec A1.6, A1.12, A3.4, Annex M, Annex P; decisions 0022, 0035, 0039, 0074, 0079; 0095
  (proposed).
