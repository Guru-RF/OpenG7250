# 0087 — The AM field of the 50 MHz band entry

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point T4, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0079 (50 MHz 0 W until P-PWR-2), 0022 §17, §43 (AM carrier limit).
- Question for ON8ST: once P-PWR-2 gives the 50 MHz maximum P50, is the AM field 25 W, or P50 / 4
  if lower (yes = (a))?

## Context

B4.8 `tx_band` holds [31:16] maximum power SSB/CW/FM and [15:0] maximum power AM. For 50 MHz both
are 0 "until P-PWR-2 gives the maximum power there" (0079). P-PWR-2 lists one value, "maximum
power at 50 MHz" (90 W in [G7250-PUDX], [G7250-RIGPIX]). A3.4c builds in an AM carrier limit of
25 W with no band named. What the AM field becomes when P-PWR-2 is set is not said.

## Decision (proposed default, (a))

1. When P-PWR-2 sets P50, the AM field of the 50 MHz entry is the AM carrier limit there: 25 W,
   or P50 / 4 if that is lower, so that 100 % modulation stays within P50 PEP. For P50 = 90 W
   it is 22.5 W.
2. It is set together with P-PWR-2, as a firmware value (0079).

## Alternatives considered

- (b) P-PWR-2 gives a separate AM value for 50 MHz, measured like P50.

## Cost

- None at the moment: the band stays at 0 W until P-PWR-2.

## Consequences

- Spec Table P-1 P-PWR-2 row; B4.8 `tx_band` row (the 50 MHz entry).

## Sources

- Spec A3.4c, B4.8, Annex P; decisions 0022, 0079; [G7250-PUDX], [G7250-RIGPIX] through B4.8.
