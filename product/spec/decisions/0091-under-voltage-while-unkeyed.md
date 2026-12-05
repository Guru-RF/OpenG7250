# 0091 — Under-voltage while unkeyed holds the inhibit

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S4, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 Decision 4, 0020 §29, 0022 §42 (supply limits and the 2 s inhibit).
- Question for ON8ST: while unkeyed, does a supply below the lower (`UNKEY`) value hold the inhibit
  (yes = (a))?

## Context

Table A3-2, supply voltage: "under-voltage while keyed: `REDUCE`, below a lower value (HIS-12)
`UNKEY` with inhibit; over-voltage: `UNKEY` with inhibit"; each inhibit lifts after 2 s inside
the range. T-B8-13 holds the over-voltage inhibit "during supply over-voltage", keyed or not, and
the PA temperature inhibit holds "while above T3". With the supply already below the lower value
while unkeyed, a key is allowed and trips within 10 ms: the T/R relay, SEND and an external
amplifier switch for nothing.

## Decision (proposed default, (a))

1. While unkeyed, a supply below the lower (`UNKEY`) value holds the inhibit as well
   (`LIMIT_INHIBIT` bit 5). It lifts after 2 s inside the range, as now.
2. Between the lower value and the range nothing acts until a key: the supply sags under load
   and recovers when unkeyed.

## Alternatives considered

- (b) Keep the text: an under-voltage below the lower value is judged only while keyed.

## Cost

- None beyond the check while unkeyed, which the sensor reads already allow.

## Consequences

- Spec Table A3-2 row "Supply voltage"; `LIMIT_INHIBIT` row of Table B8-2.
- T-B8-14 extended: with the supply below the lower value while unkeyed, an arm is rejected
  with `INHIBITED`, and an armed radio shows `TX_ARM_STATE` state 2.

## Sources

- Spec Table A3-2, Table B8-2, T-B8-13, T-B8-14; decisions 0007, 0020, 0022.
