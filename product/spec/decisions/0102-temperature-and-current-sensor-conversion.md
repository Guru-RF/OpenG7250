# 0102 — Temperature and current sensor conversion, a new Annex P entry

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m2-control-telemetry-open-points.md`
  point M2-4, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0006 (telemetry registers), 0035 (Annex P, freeze rule), 0039 (calibration set);
  0094, 0095 (proposed).
- Question for ON8ST: is P-SEN-6 added to Annex P and to the freeze rule as below (yes = (a))?

## Context

`TLM_PA_TEMP` (m°C), `TLM_PA_CURRENT` and `TLM_SUPPLY_CURRENT` (mA) are valid "once calibrated
(P-SEN-1; HIS-11)" (Table B8-1, group 3). P-SEN-1 covers forward and reflected power and, through
`cal_supply_c`, the supply voltage. P-SEN-4 is the filter time constant. No entry holds the law
from a raw word to m°C or mA. The registers can never become valid, and the temperature limits
T1–T4 and the current limit act on values that no parameter defines.

## Decision (proposed default, (a))

1. New Annex P entry **P-SEN-6**: the conversion of each PA temperature sensor (0–3) and of the PA
   and supply current sensors from the raw word to m°C and mA. HIS-11. Placeholder: the registers
   invalid in `SENSOR_VALID`, the raw words readable (0098, proposed).
2. P-SEN-6 is in the freeze rule (it is in group P-SEN; under 0096 the rule names P-SEN-1 to
   P-SEN-4 and P-SEN-6).
3. Kind under 0094: board (the sensor law), with a per-unit offset if the measurements show one.
4. Encoding, proposed with 0095's rules: per sensor, kind (u8, as 0098), index (u8), law (u8: 0
   linear, 1 table), then for linear an offset (i32, milli-units) and a scale (i32, 10⁻⁶
   milli-units per count), and for a table a point count (u8) and points (raw u16, value i32).

## Alternatives considered

- (b) Widen P-SEN-1 to all sensors. It mixes the power detector law (unit) with the sensor laws
  (board) in one value.

## Cost

- None at the moment; it names a value the measurements must deliver anyway.

## Consequences

- Spec Annex P (new row P-SEN-6; freeze rule), Table B8-1 group 3 ("P-SEN-1 and P-SEN-6"),
  Table A3-2 (PA temperature and current rows name P-SEN-6).
- Test: with a simulated P-SEN-6, a raw temperature word gives the expected m°C in `TLM_PA_TEMP`
  and the sensor's bit in `SENSOR_VALID`.

## Sources

- Spec Table A3-2, Table B8-1, Table B8-2, Annex P; decisions 0006, 0035, 0039; 0094, 0095,
  0096, 0098 (proposed).
