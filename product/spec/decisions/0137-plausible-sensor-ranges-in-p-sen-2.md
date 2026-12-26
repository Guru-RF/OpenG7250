# 0137 — Where the sensor plausibility row gets its ranges

- Status: accepted (ON8ST, 2026-12-12, (a), relayed by the openg7250 session); proposed
  2026-12-12. From fw-m3's question on Table A3-2's sensor plausibility row, relayed by the
  openg7250 session; reading by this session the same day.
- Date: 2026-12-12
- Builds on: Table A3-2 "Sensor plausibility" (missing, stuck, out of range; HIS-11), 0090
  (judged only once `tx` bit 4 = 1), 0094 (a board value counts as held when the build holds it),
  0098 (`GET_SENSORS_RAW`: sensor kinds and indexes, raw words), 0106 (Table P-4 encodings,
  P-SEN-2), 0102 (P-SEN-6 conversion laws); Annex P Tables P-1 and P-4; Annex X3 T-A1-105.
- Question for ON8ST: may P-SEN-2, the board value that already gives each sensor's read period
  and detection time, also give each sensor's plausible range of raw words, so that "missing" and
  "out of range" have a value to be judged against (yes = (a))?

Applied (2026-12-12, at acceptance): Annex P Tables P-1 and P-4, P-SEN-2; Table A3-2's sensor
plausibility row, the three criteria; T-A1-105, the case.

## Context

Table A3-2's sensor plausibility row enters `FAULT` (`SENSOR_IMPLAUSIBLE`, class 2) when a
sensor is missing, stuck or out of range, once `tx` bit 4 = 1 (0090). P-SEN-2 (Table P-4, 0106)
gives, per sensor (kind and index as 0098), the read period, the response time and the
detection time. Nothing in the stored set, the build or the text gives the range a raw word must
lie in, so "out of range" and "missing" have no bound; "stuck" has its time (P-SEN-2) but no
rule for what counts as unchanged. fw judges nothing for want of a value.

The range belongs to the board: it follows from the sensor circuit and the ADC (HIS-11), not
from the unit, as the detection time already does. It is in raw words, because a range in
converted units would make the plausibility check depend on the calibration it is meant to
guard (P-SEN-1, P-SEN-6).

## Decision (proposed default, (a))

1. Table P-4, P-SEN-2: each sensor entry gains a plausible range of raw words, low and high
   (u16, u16, low below high). A P-SEN-2 whose range has low at or above high does not decode
   (48; A1.12 item 1).
2. Table A3-2, sensor plausibility, judged against P-SEN-2 per sensor:
   - **missing:** no word read within the sensor's detection time (a failed or absent read);
   - **out of range:** a raw word below low or above high, at a read;
   - **stuck:** the same raw word at every read for longer than the detection time, where the
     row expects the value to change.
3. Until the build holds P-SEN-2 the row judges nothing, as today; `tx` bit 4 needs the board
   values of the freeze rule, so no transmit runs unjudged (0090, 0094).
4. Spec text: Table P-4 P-SEN-2, the two fields; Table P-1 P-SEN-2, "plausible raw range"; Table
   A3-2's row, the three criteria. T-A1-105 gains a P-SEN-2 with low at or above high; a
   reference-model test of the three criteria is added to the row's tests (tb).

## Alternatives considered

- (b) A new board value (P-SEN-7) for the ranges: the same content, one more id and entry;
  P-SEN-2 is already the per-sensor board entry the row cites.
- (c) A fixed table in the text (for example: implausible at the ADC's rails 0 and full scale):
  no HIS needed, but a rail can be a real reading for some circuits and a broken sensor need not
  read at a rail; it would not be the board's range.
- (d) Pending until HIS-11 says more: nothing to build; the row stays a rule without a value.

## Recommendation

(a). The range is a board fact like the detection time beside it; raw words keep the check
independent of the calibration; the criteria become testable on the reference model with
simulated values now, and the radio's values come with HIS-11.

## Cost

- Spec text: Tables P-1, P-4 and A3-2, one entry each; T-A1-105 one case.
- Firmware: two fields in the P-SEN-2 decoder; the three checks.
- tb: the simulated P-SEN-2 gains ranges (tb's table of simulated values); the tests above.
  ctl: none.

## Consequences

- Applied as above. The reference-model test of the three criteria is tb's to add to the row's
  tests; tb's simulated P-SEN-2 gains ranges.

## Sources

- Spec Table A3-2 "Sensor plausibility", Annex P Tables P-1 and P-4 (P-SEN-1, P-SEN-2, P-SEN-6),
  A1.12 item 1, T-A1-105; decisions 0090, 0094, 0098, 0102, 0106; fw-m3's question relayed by the
  openg7250 session (2026-12-12).
