# 0101 — RX attenuator and preamplifier on level 1

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m2-control-telemetry-open-points.md`
  point M2-3, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0005 rule 1 (fields not identical in meaning are ignored), 0020 §3 (groups), 0022
  §2 (RF-path fields deferred while keyed); Annex P P-RF-4.
- Question for ON8ST: once P-RF-4 is set, is byte 1443 honoured to the nearest step, with a
  preamplifier register and a front-end state in group 6 (yes = (a))?

## Context

High Priority byte 1443 (step attenuator ADC0, 0–31 dB in [P2]) is ignored, because the G7250
attenuator is a bit of SPI1 chain B with steps pending hardware (P-RF-4). DUC-specific byte 59
(RX attenuator during TX) is "ignored until P-RF-4 is set", so it will be honoured; byte 1443
will not. [P2] has no preamplifier field the G7250 uses. Group 6 (front end and filters) is
reserved. M2 asks that the front end work.

## Decision (proposed default, (a))

1. Once P-RF-4 is set, byte 1443 is honoured: the radio applies the attenuator step nearest to
   the requested dB, the higher attenuation on a tie. Before that, it stays ignored.
2. New group 6 registers, present (record `regmap_groups` bit 6 = 1) once P-RF-4 is set:
   - `RX_PREAMP` 0x0600, W, owner: 0 off, 1 on; other values `BAD_VALUE`;
   - `FRONTEND_STATE` 0x0601, RO, event: [7:0] attenuation applied in dB, bit 8 preamplifier on.
3. Both are RF-path changes of A3.9: byte 1443 deferred while keyed (as now, Table B7-2 note);
   `RX_PREAMP` refused with `KEYED` while keyed. Both are RX-side settings for A3.6 and B5.4,
   with the P-RF-5 defaults at power-on and for another host.
4. Until P-RF-4 is set the P-RF-4 placeholder holds (preamplifier off, attenuator at its first
   known position or unwritten); group 6 stays absent.

## Alternatives considered

- (b) Keep byte 1443 ignored in r1.0 and list it as a deviation (Annex X1). The host then has no
  attenuator or preamplifier control on level 1.

## Cost

- Firmware: one mapping table from P-RF-4 and two registers.
- Host: a generic P2 host's attenuator works as it does on other radios, to the nearest step.

## Consequences

- Spec Table B7-2 byte 1443 row, Table B8-1 group 6, Table B8-2 (two rows), Annex P P-RF-4 row
  (steps in dB), B4.8 `regmap_groups`.
- Tests on the reference model with simulated P-RF-4 steps of 0, 10 and 20 dB: 1443 = 12 gives
  10, 15 gives 20; a change while keyed applies after the unkey; `RX_PREAMP` while keyed gets
  `KEYED`.

## Sources

- Spec A3.6, A3.9, B4.8, B5.4, Table B7-2, Table B8-1, Table B10-1, Annex P; decisions 0005, 0020,
  0022.
