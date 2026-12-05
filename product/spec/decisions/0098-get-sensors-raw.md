# 0098 — Raw sensor words over the management channel (GET_SENSORS_RAW)

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. On a g7250ctl question (the P-SEN logger),
  relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0006 (raw words in the standard fields; "raw readings behind the engineering-unit
  values ... via the management channel, not via extra register map entries"), 0008 (management
  channel), 0039 (calibration set), 0074 (management payloads).
- Question for ON8ST: is `GET_SENSORS_RAW` 0x0063 added as below (yes = (a))? Item 2's index and
  the test were amended on 2026-12-01, after 0098 went on the list.

## Context

B9.5: "Raw readings behind the engineering-unit registers and calibration writes go through the
management channel, not the register map (0006, Consequences; A1)". Table A1-2 has no command
that reads them. The High Priority status packet carries raw words only for forward, reverse and
exciter power and the supply voltage (B9.2, B9.3), and only to the owner of a P2 session. The PA
temperature sensors (`TLM_PA_TEMP`, 0x0300–0x0303) and the PA current (`TLM_PA_CURRENT`,
0x0304) are registers in engineering units, invalid in `SENSOR_VALID` until P-SEN-1 and P-SEN-2
are set. So the measurements that set P-SEN cannot read those sensors through the firmware at all,
and no sensor can be read without a P2 session.

## Decision (proposed default, (a))

1. New management command `GET_SENSORS_RAW` 0x0063. It needs no authentication and is answered
   with or without a P2 session, on any level, under the rate limits of A1.10, like `GET_STATS`.
2. Request: empty. Reply: uptime of the reply in ms (u32), entry count (u8), then per entry:
   - kind (u8): 0 forward power, 1 reverse power, 2 PA temperature, 3 supply voltage, 4 supply
     current, 5 PA current, 6 exciter power (the order of record field `telemetry`, B4.8, with
     exciter power added);
   - index (u8): the sensor's number within its kind (0–3 for PA temperature, as
     `TLM_PA_TEMP`; else 0). This hardware has one PA temperature input (record `telemetry`
     bit 2; ADC1, [HIS] HIS 85), so the reply holds PA temperature index 0 only, and none for 1–3
     (amended 2026-12-01, before acceptance, on fw's review of prep/all2: the first test expected
     indices 0–3);
   - raw word (u16): the ADC word as read, not converted, not filtered, not judged;
   - read time (u32): the uptime in ms at which the word was read.
3. The reply lists every sensor the hardware has (HIS-11), whether or not the calibration set
   holds its constants, and the same words the safety core reads. A sensor that has no reading yet
   is left out.
4. Reading changes nothing: no limit, fault or plausibility judgment depends on it.
5. Values are MSB first (B2.5); a host ignores kinds it does not know.

## Alternatives considered

- (b) Raw registers in the register map (for example 0x0310–0x0316). This is against 0006
  (Consequences: "not via extra register map entries"), and it reaches only the owner of a P2
  session.

## Cost

- Firmware: one read-only command over values it already holds.
- g7250ctl: one command; the P-SEN logger polls it.

## Consequences

- Spec Table A1-2 (new row 0x0063), Annex M Table M-1 (request and reply), B9.5 (names the
  command).
- One test: with no calibration set, `GET_SENSORS_RAW` from a host without a session lists
  one entry per sensor the record's `telemetry` field reports: forward and reverse power, PA
  temperature index 0 only, supply voltage and PA current, with raw words that follow the
  simulated inputs; no entry for PA temperature 1–3 or for a separate supply current (bit 4 = 0);
  the radio's state does not change (reference model). (Amended 2026-12-01: the first text
  expected PA temperature 0–3.)

## Sources

- Spec A1.10, B2.5, B4.8, B8 Table B8-2, B9.2, B9.3, B9.5, Annex M; decisions 0006, 0008, 0039,
  0074.
