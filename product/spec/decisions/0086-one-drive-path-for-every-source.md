# 0086 — One drive path for every TX source

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point T3, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 rule 4 (drive and `REDUCE`), 0022 §62 (the PEP estimate), 0046 (keyer timing).
- Question for ON8ST: does the drive level set the power of the radio's own keyer as well
  (yes = (a))? The test line was amended, and point 4 (`REDUCE` on the drive path) added, on
  2026-12-01, after 0086 went on the list.

## Context

B10.8 says "High Priority byte 345 is honoured" (the [P2] DUC0 drive level, Table B7-2). A3.4c
names "the host's DUC I&Q after the drive scaling, the keyer's CW waveform, the tune carrier" as
the samples of the crest-factor estimate, which reads as if the drive scales only the host's
samples. P-PWR-1 maps the drive to forward power through DAC channel 1 ([HIS] HIS 85). Whether
the drive also sets the power of CWX (B10.5a) and KEY (B10.9) is not said.

## Decision (proposed default, (a))

1. The drive level of High Priority byte 345 sets the forward power of every TX source: PTT
   with DUC I&Q, CWX and KEY, through the mapping of P-PWR-1. `REDUCE` lowers that same path.
2. The ATU tune cycle alone uses the tune power (A3.9b item 3).
3. Whether the drive acts by DAC channel 1, by scaling the DUC samples, or both, is the
   firmware's choice within P-PWR-1. The crest factor does not depend on the scale.
4. **`REDUCE` on the drive path** (added 2026-12-01, before acceptance, on fw's review of
   prep/all2). `REDUCE` lowers the drive in force, the drive that P-PWR-1 maps to power, for
   whichever source is keyed: PTT with DUC I&Q, CWX or KEY. For forward power and supply voltage
   it lowers the drive until the value is back inside its limit. For SWR and PA temperature it
   caps the drive at the one P-PWR-1 maps to `P_swr` or `P_temp` (A3.4a). The drive in force is
   the lower of the host's drive level (byte 345, never changed by the radio, 0007 rule 4) and
   the reduced drive. A reduction holds over a change of source within one transmission, and it
   lifts as Table A3-2 says for its row. A keyer that has its own amplitude control does not
   bypass it. How far each step of the loop lowers the drive is the firmware's choice; the
   reaction times of Table A3-2 bound the result, not the step. The ATU tune carrier is under the
   same caps and loop: its drive is the lower of the tune power and the reduced drive, and a
   limit unkey ends the cycle (A3.9b item 6). (Sharpened later on 2026-12-01, before
   acceptance, on fw-m2's build: the step size and the tune carrier were left open.)

## Alternatives considered

- (b) The keyer transmits at a fixed power (the limit in force), and the drive level acts on DUC
  I&Q only. A host could not set CW power with the drive, which [P2] hosts expect to do.

## Cost

- None beyond the text: one drive path is the simpler build.

## Consequences

- Spec B10.8 gains one sentence; A3.4c "after the drive scaling" becomes "at the drive in
  force".
- One test on the reference model: CWX at drive 128 and at drive 255 gives the two powers
  that P-PWR-1 maps those drives to, each bounded by *L* (A3.4; with 0085 the drive is also
  capped at the key). (Amended 2026-12-01, before acceptance, on a test-bench question: a
  mapping may give more than *L* at full drive, and the limits, not the mapping, bound it.)
  With a simulated forward power over the bound during CWX, `REDUCE` lowers the keyer's power,
  and byte 345 reads unchanged (point 4).

## Sources

- Spec A3.4c, A3.9b, B10.5a, B10.8, B10.9, Table B7-2, Annex P P-PWR-1; decisions 0007, 0022,
  0046.
