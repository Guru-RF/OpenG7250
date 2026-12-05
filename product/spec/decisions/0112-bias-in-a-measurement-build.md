# 0112 — The bias in a measurement build

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From `analysis/measurement-protocols.md` open
  point O1, on a backlog request relayed by the openg7250 session.
- Date: 2026-12-01
- Builds on: 0039 (calibration set), 0105 (measurement build, proposed), 0094 (P-PWR-5 a unit
  value, proposed), 0106 (P-PWR-5 encoding, Table P-4, proposed).
- Question for ON8ST: does a measurement build take its transmit bias from P-PWR-5 in the stored
  calibration set, even when the set is incomplete (yes = (a))?

## Context

0105 lets a measurement build arm without a complete calibration set while the measurement flag
is set, so that the values measured with RF on can be measured at all. It does not say where the
transmit bias comes from. P-PWR-5 (the safe transmit bias per unit, DAC channels 2, 7 and 8,
[HIS] HIS 85) is itself one of the values to measure, and its placeholder is "bias channels at
0" (Table P-1). With the bias at 0, the PA gives no output, so no keyed step of
`analysis/measurement-protocols.md` can run, the bias step (6.1) included.

A1.12 already allows an incomplete set: `SET_CALIBRATION` replaces the set as a whole, is
validated value by value, and `tx` bit 4 is 1 only when the set holds every value of the
freeze rule. So a set holding only P-PWR-5 can be stored today. Only the use of that value
before the set is complete is missing.

## Decision (proposed default, (a))

1. In a measurement build, while the measurement flag is set, the bias while keyed is P-PWR-5
   from the stored calibration set, whether or not the set is complete. With no P-PWR-5 in the
   set, the bias stays at 0.
2. Outside the keyed state the bias channels are at 0, as in the safe state (A3.6); nothing in
   this decision changes the safe state.
3. The operator sets the bias step by step with `SET_CALIBRATION`, holding P-PWR-5 (and any unit
   value already measured), between sessions and unarmed (A1.12 item 1: refused with 57 during a
   P2 session and 50 while armed or keyed). Each write is logged (A1.12 item 2). The set that
   remains at the end holds the value that passed the protocol.
4. A release build is not changed: without `tx` bit 4 it refuses every arm (`NOT_CALIBRATED`),
   so a P-PWR-5 in an incomplete set is never used there.
5. Bench condition, added to those of 0105 item 6: during the bias step, the laboratory supply's
   current limit is set just above the quiescent current the PA's rating gives (HIS-12).

## Alternatives considered

- (b) A measurement-only command that sets the bias codes in RAM, like the flag of 0105. It is
  faster (no session end between steps) but adds a second command to measurement builds, and a
  value that is not in the set the unit keeps.
- (c) A provisional bias built into the measurement build. It is one value for every unit,
  although P-PWR-5 is a value per unit (0094), and too high a value cannot be undone from the
  bench.

## Cost

- Firmware: in a measurement build, read P-PWR-5 from the stored set at the key, as a complete
  set would. No new command.
- g7250ctl: the bias step writes a set per step (protocol 6.1).

## Consequences

- Spec Annex P, the paragraph "Measurement build" of 0105 (one sentence on the bias).
- Test: on the reference model in a measurement build with the flag set, a set holding only
  P-PWR-5 gives those DAC codes while keyed and 0 unkeyed; with no P-PWR-5 in the set the codes
  stay 0 while keyed; a release build with the same set refuses the arm with `NOT_CALIBRATED`.
- `analysis/measurement-protocols.md` 6.1 and O1 follow.

## Sources

- Spec A1.12, A3.6, Annex P (Table P-1 P-PWR-5 row, Table P-4); decisions 0039; 0094, 0105,
  0106 (proposed); `analysis/measurement-protocols.md` O1; [HIS] HIS 85.
