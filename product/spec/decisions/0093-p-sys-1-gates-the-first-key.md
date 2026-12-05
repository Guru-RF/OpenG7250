# 0093 — P-SYS-1 gates the first key on the radio

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S6, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 (M4 waits for a mitigation if the PA can key from floating lines), 0035
  (freeze rule), 0045 (safe state within 20 µs), 0075 (HIS-21 residual).
- Question for ON8ST: does the first key on the radio wait until P-SYS-1 is shown, or a
  mitigation is decided (yes = (a))?

## Context

A3.6: "if the PA can key from floating lines, M4 waits for a mitigation (0007)". P-SYS-1 (pin
states between reset and the boot stage's GPIO init) has the placeholder "outside this spec
before the boot stage runs". The freeze rule of Annex P names groups P-RF, P-PWR, P-SEN and
P-TIM and some single entries, not P-SYS-1. So `tx` bit 4 can become 1 with P-SYS-1 still open,
and the wait that A3.6 asks for is not enforced. P-SYS-1 is a board property, not a per-unit
measurement, so it does not fit the calibration set.

## Decision (proposed default, (a))

1. The first key on the radio needs one of these:
   - P-SYS-1 shown: the board holds the safe levels from reset to the boot stage;
   - a mitigation decided by ON8ST.
2. This is a gate for M4 on the radio, recorded in the P-SYS-1 row of Table P-1 and in the M4
   row of design note §6.
3. It is not a calibration entry and does not change `tx` bit 4.

## Alternatives considered

- (b) Add P-SYS-1 to the freeze rule as a board value (with 0094 (b)), so that `tx` bit 4
  enforces it in the build.

## Cost

- A scope measurement of the RF control pins at power-on and at each kind of reset.

## Consequences

- Spec Annex P, P-SYS-1 row; design note §6, M4 row.

## Sources

- Spec A3.6, Annex P; design note §6; decisions 0007, 0035, 0045, 0075; 0094 (proposed).
