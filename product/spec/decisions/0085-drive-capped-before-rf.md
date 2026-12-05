# 0085 — Drive capped at the key, before RF

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point T2, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 Decision 4 (limits), 0022 §52, §53 (one mapping for every limit in force;
  tune power set before RF), 0035 (freeze rule).
- Question for ON8ST: is the drive capped from P-PWR-1 at every key, before RF (yes = (a))?

## Context

Table A3-2 acts on forward power only after a measurement: `REDUCE` "≤ 10 ms after the bound of
Table A3-3 is exceeded in the 100 ms window", and the detector response before that sample is
hardware (P-SEN-2). For the ATU tune cycle alone, the power is set "before RF starts" (A3.4 rule
5, A3.9b item 3). With *L* = 5 W (a C-3 limit for a licence or a transverter) and drive 255, the
first 10 ms plus the detector response of a PTT or CW transmission may run at full power. The
limit then protects the PA, but not the licence or a device the radio drives.

## Decision (proposed default, (a))

1. Once P-PWR-1 is set, at every key, before RF, the radio MUST cap the drive it commands at
   the drive that P-PWR-1 maps to *L* for the band in use; for class AM, to the bounds of Table
   A3-3 for AM.
2. The closed loop of Table A3-2 (`REDUCE`, then `UNKEY`) stays as the backstop.
3. This is the rule of A3.4 rule 5 for the tune power, widened to every key. P-PWR-1 is in the
   freeze rule (group P-PWR), so no key happens before the mapping exists.
4. P-PWR-1 is per band where the hardware needs it (a question for HIS-12).

## Alternatives considered

- (b) Keep the text, and state as a known limit in A3.4c that a transmission may exceed *L* for
  at most 10 ms plus the detector response.

## Cost

- Firmware: one lookup at the key; P-PWR-1 must be good enough to set the cap (the margin of
  P-PWR-3 covers its error).
- Host: none.

## Consequences

- Spec A3.4 rule 4 (or a new A3.4e), Table P-1 P-PWR-1 row ("per band where needed").
- One test on the reference model: with *L* = 5 W and drive 255, no 100 ms window shows more
  than 5 W plus the margin of P-PWR-3, from the first window.

## Sources

- Spec A3.4, A3.4c, A3.9b, Table A3-2, Table A3-3, Annex P; decisions 0007, 0022, 0035.
