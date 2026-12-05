# 0090 — When sensor plausibility is judged

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S3, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 Decision 4 and 5 (limits, fault state), 0039 (calibration set, `tx` bit 4),
  0022 §5.
- Question for ON8ST: once `tx` bit 4 = 1, are "missing" and "out of range" judged at every read,
  and "stuck" only where a change is expected (yes = (a))?

## Context

Table A3-2 "Sensor plausibility": "sensor missing, stuck or out of range", action `FAULT`. The
P-SEN-2 placeholder says "sensors read, but not used for limits while TX is disabled". The text
is silent for a calibrated radio that is unarmed. "Stuck" cannot be judged for forward power
while no RF is commanded, because 0 is then the right value.

## Decision (proposed default, (a))

1. With `tx` bit 4 = 0, sensors are read and reported, never judged (as now).
2. Once `tx` bit 4 = 1, "missing" and "out of range" are judged at every read, armed or not,
   keyed or not, from the first read after start.
3. "Stuck" is judged only where the value is expected to change: forward and reflected power
   while RF is commanded; PA temperature and supply over a time that P-SEN-2 gives.
4. The fault is `SENSOR_IMPLAUSIBLE`, class 2, so a sensor broken at start keeps the radio in RX
   only until a reset (0089).

## Alternatives considered

- (b) Judge sensors only while armed. A broken sensor is then found only at the arm, and an
  unarmed radio reports a broken sensor's values as valid.

## Cost

- Firmware: the plausibility check runs from start.
- Annex P: P-SEN-2 gains the time for "stuck".

## Consequences

- Spec Table A3-2 row "Sensor plausibility"; Table P-1 P-SEN-2 row.
- One test on the reference model: with `tx` bit 4 = 1 and unarmed, a temperature sensor model
  that reads out of range gives `SENSOR_IMPLAUSIBLE`; with `tx` bit 4 = 0 it gives none.

## Sources

- Spec A3.5, Table A3-2, Table B8-3, Annex P; decisions 0007, 0022, 0039; 0089 (proposed).
