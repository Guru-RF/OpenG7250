# 0096 — P-SEN-5 out of the freeze rule

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From
  `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md` point D3, on a backlog request relayed by
  the openg7250 session.
- Date: 2026-11-30
- Builds on: 0035 (freeze rule), 0011 (level 2 after G6).
- Question for ON8ST: does the freeze rule name P-SEN-1 to P-SEN-4 only, leaving out P-SEN-5
  (yes = (a))?

## Context

The freeze rule of Annex P names "every parameter of groups P-RF, P-PWR, P-SEN and P-TIM".
P-SEN-5 is the receive level in dBm for level 2's `RX_SENSORS` (part C; G6). Transmit on level 1
then waits for a receive calibration that level 1 does not use.

## Decision (proposed default, (a))

1. The freeze rule names P-SEN-1 to P-SEN-4. P-SEN-5 stays pending for level 2.
2. P-RF-4 stays in the freeze rule (it holds the RX attenuation during TX), and so does P-RF-5
   (the RX default state is also the front end's state at power-on).

## Alternatives considered

- (b) Keep the whole group. TX then waits for an RX calibration with no effect on transmit.

## Cost

- None.

## Consequences

- Spec Annex P, freeze rule; A1.12 item 3 follows it.

## Sources

- Spec A1.12, Annex P, part C (`RX_SENSORS`); decisions 0011, 0035.
