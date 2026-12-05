# 0100 — ATU in or out on level 1 (ATU_MODE)

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m2-control-telemetry-open-points.md`
  point M2-2, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0032 (the firmware drives the ATU; `ATU_STATE` 5 until P-ATU-1), 0005 option D
  (Apollo ATU bit ignored), 0022 §2, §22, §28, §38 (ATU relays, recall, after the cycle);
  0103 (proposed).
- Question for ON8ST: is the register `ATU_MODE` 0x0402 added as below (yes = (a))?

## Context

`ATU_STATE` reports "off or bypassed" and "in line", and A3.9 and A3.9b item 7 speak of "an
ATU in/out change", but no field or register switches the ATU in or out: the only ATU register
a host writes is `ATU_TUNE`, and General byte 58 bit [1] (Apollo ATU) is ignored.

## Decision (proposed default, (a))

1. New register `ATU_MODE` 0x0402, W, owner: 0 bypass, 1 in line; other values `BAD_VALUE`.
   In line means: the stored tuned state for the frequency in use (0103), or bypass where none is
   stored (A3.9b item 7).
2. Until P-ATU-1 is set, a write gets `NOT_CALIBRATED` and the answer carries 0; `ATU_STATE`
   stays 5.
3. The ATU in/out state is an RF-path relay of A3.9: refused with `KEYED` while keyed; in a gap
   between CW elements it ends the hang delay (`TX_STATE` unkey reason 6); during a tune cycle,
   refused with `KEYED`.
4. A change sets `ATU_STATE` to 0 or 1 and ends a standing 4 (failed), as A3.9b item 7 says for
   an in/out change.
5. Default bypass at power-on and when another host starts the next session; kept for the same
   host and at a takeover, as the antenna (0099). `ATU_TUNE` = 1 with `ATU_MODE` = 0 puts the ATU
   in line for the cycle; the mode becomes 1 if the cycle ends tuned and stays as it was
   otherwise.

## Alternatives considered

- (b) Honour General byte 58 bit [1] (Apollo ATU enable) as in/out. 0005 option D rejected it:
  the Apollo bit does not mean the same on this radio.

## Cost

- Firmware: one register in group 4.

## Consequences

- Spec Table B8-2 (new row), A3.9 and A3.9b item 7 (name the register), Annex P P-ATU-1 row.
- Tests: before P-ATU-1, `NOT_CALIBRATED`; with a simulated P-ATU-1, 1 and 0 give `ATU_STATE`
  1 and 0; while keyed, `KEYED`; a 4 ends at the next in/out change.

## Sources

- Spec A3.9, A3.9b, Table B7-1, Table B8-2, Annex P; decisions 0005, 0022, 0032; 0099, 0103
  (proposed).
