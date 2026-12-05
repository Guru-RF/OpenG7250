# 0097 — One power calibration for the safety core and the host

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From
  `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md` point D4, on a backlog request relayed by
  the openg7250 session.
- Date: 2026-11-30
- Builds on: 0006 option 2A (raw words, the [P2] formula, the record constants), 0022 §62 (the
  PEP estimate).
- Question for ON8ST: does the safety core use the same P-SEN-1 constants as the host formula
  (yes = (a))?

## Context

B9.3: "The safety core uses its own calibrated values, not these words through the host
formula; host display and firmware limits can differ where the formula does not fit exactly".
If the safety core has a calibration of its own, P-SEN-1 must hold two calibrations, and the
spec does not say what the second one looks like.

## Decision (proposed default, (a))

1. The safety core uses the P-SEN-1 constants through the [P2] Appendix A formula, the same as a
   host does (B9.3).
2. Only if the measurements show the formula off by more than the margin of P-PWR-3 does P-SEN-1
   gain a per-band table of points (raw word to mW) for the safety core. That is decided then,
   with the data, as a change of the encoding of 0095.

## Alternatives considered

- (b) A separate safety-core calibration from the start: a per-band table of points in P-SEN-1
  besides the record constants.

## Cost

- None now; one table later if the data need it.

## Consequences

- Spec B9.3 (one sentence); Table P-1 P-SEN-1 row.

## Sources

- Spec B9.3, A3.4c, Annex P; decisions 0006, 0022; 0095 (proposed).
