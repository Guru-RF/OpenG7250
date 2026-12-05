# Open points for control and telemetry (M2)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-11-30. Input to decisions; changes nothing normative by itself. Each
  point has a proposed decision, 0099 to 0103, status proposed.
- Scope: what fw-m2 reads first. Design note §6, M2: "Control and telemetry: frequency, antenna,
  filters, ATU; forward/reflected power, temperature, supply ... every control in the P2 field
  table and the G7250 register map works and is confirmed; telemetry at the specified rates".
  Sections read: B7 (Tables B7-1, B7-2), B8 (Tables B8-1 to B8-3), B9, B4.8 (`antennas`,
  `telemetry`, `regmap_groups`), A3.1b, A3.6, A3.9, A3.9b, Annex P (P-RF, P-ANT-1, P-ATU-1,
  P-SEN).
- Sources: the spec at `spec/draft` 1488d57 and the decisions it cites. Nothing from the RE side.
- Wideband (B6.10) is out of scope here; it was answered on 2026-11-29 (offered from M2 once a
  raw ADC0 source is cleared in the HIS).

## Summary

| # | Point | Proposal | Decision |
|---|-------|----------|----------|
| M2-1 | No antenna selection on level 1 | `ANT_SELECT` 0x0501, `READ_ONLY` until P-ANT-1 | 0099 |
| M2-2 | No ATU in/out on level 1 | `ATU_MODE` 0x0402, `NOT_CALIBRATED` until P-ATU-1 | 0100 |
| M2-3 | RX attenuator and preamplifier: no working control | byte 1443 honoured once P-RF-4 is set, to the nearest step; preamplifier and state in group 6 | 0101 |
| M2-4 | PA temperature and current have no conversion in Annex P | new P-SEN-6, in the freeze rule | 0102 |
| M2-5 | ATU tuned states: where kept, and per what | RAM only in r1.0, per (`tx_band` entry, antenna) | 0103 |

## M2-1 — No antenna selection on level 1

**Text.** Table B7-2: the Alex 0 and Alex 1 words are "ignored: the G7250 front end is driven by
its own shift registers, not by Alex boards" (0005 option D, rule 1). Table B8-2 has only
`ANT_STATE` (RO). B8.3: "Registers for antenna selection ... are reserved in their blocks until
the HIS answers". Record `antennas` bit 8 "host can select" (HIS-06). P-ANT-1's placeholder
names TCI (`G7250_ANT` set answered with `READ_ONLY`) but gives level 1 nothing. A3.9 treats
the antenna as an RF-path relay that "an owner's change" can request.

**Gap.** M2 asks that antenna control work. On level 1 no field or register can select an
antenna, even once P-ANT-1 is set.

**Proposal.** 0099: a register `ANT_SELECT`.

## M2-2 — No ATU in/out on level 1

**Text.** `ATU_STATE` reports 0 "off or bypassed" and 1 "in line"; A3.9b item 7 and the
`ATU_STATE` row mention "an ATU in/out change"; A3.9 lists "ATU in/out" among the RF-path
relays an owner may change. The only ATU register a host writes is `ATU_TUNE`. General byte 58
bit [1] (Apollo ATU) is ignored (0005 option D).

**Gap.** Nothing switches the ATU in or out, so an ATU in/out change cannot happen on level 1.

**Proposal.** 0100: a register `ATU_MODE`.

## M2-3 — RX attenuator and preamplifier

**Text.** Table B7-2 byte 1443 (step attenuator ADC0) is "ignored: the G7250 attenuator is a bit
of SPI1 chain B with steps pending hardware (P-RF-4), not identical in meaning". Table B10-1
byte 59 (RX attenuator during TX) is "ignored until P-RF-4 is set", so it will be honoured.
[P2] has no preamplifier field the G7250 can use (the Alex words are ignored). Group 6 (front end
and filters) is reserved, "0 in this version" (Table B8-1). P-RF-4's placeholder: preamplifier
off, attenuator at its first known position.

**Gap.** M2 asks that filters and the front end work. Byte 1443 stays ignored even once its
steps are known, while byte 59 is honoured. No path sets the preamplifier.

**Proposal.** 0101.

## M2-4 — PA temperature and current have no conversion in Annex P

**Text.** `TLM_PA_TEMP` (m°C), `TLM_PA_CURRENT` and `TLM_SUPPLY_CURRENT` (mA) are engineering-unit
registers, invalid in `SENSOR_VALID` until calibrated (Table B8-1 group 3: "values valid once
calibrated (P-SEN-1; HIS-11)"). P-SEN-1 covers forward and reflected power (and, through
`cal_supply_c`, the supply voltage). P-SEN-4 is the temperature filter's time constant. No entry
of Table P-1 holds the law from a raw word to m°C or to mA.

**Gap.** The temperature and current registers can never become valid, and the PA temperature
limits (T1–T4) and the current limit (Table A3-2) act on values that no parameter defines.

**Proposal.** 0102: a new P-SEN-6.

## M2-5 — ATU tuned states: where kept, and per what

**Text.** A3.9b item 7: a cycle that ends tuned "leaves its result stored for the TX frequency
where the ATU stores states (HIS-08), and the next key recalls it". A3.6: after P-ATU-1 the ATU is
"as stored per band". P-ATU-1 includes "where tuned states are stored". 0032: the firmware drives
the ATU itself; there is no ATU controller. 0055 point 3: "The radio starts no flash work on its
own during a P2 session"; flash work never overlaps an arm.

**Gap.** Since the firmware drives the ATU, the firmware stores the tuned states. A tune runs while
armed, inside a session, so the state cannot go to the flash store then. The text also does not
say per what a state is stored (band, frequency segment, antenna).

**Proposal.** 0103.
