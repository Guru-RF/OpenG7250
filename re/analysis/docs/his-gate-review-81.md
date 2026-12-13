# HIS gate review 81: tb/v1.1 eae1cef3..832a1670 and spec/draft b59bf014..2ea763d3

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The request named tb/v1.1 83c9d7c1..832a1670. The last cleared tb head is eae1cef3 (review 80),
so the range reviewed is `git log 832a1670 ^eae1cef3`: 14 commits, no merges. Two of them are a gap
the request did not name:

- 5ca682dc arm_sensors keeps a running session alive during its supply wait
- 83c9d7c1 T-A2-09: A's session kept alive across the GET_STATS baseline

The others: 223843d3, 997e688d, 4fa12e5e (D: tx_path gates), 26cb0baf (B: raw words), fad2aa40,
2b11a696, 9bfa928a (the whole-row parts, groups 1-3), e5935e93 and 16f5f3f3 (T-B9-01, spec
41144da8), 67987e5e, ecd35afe and 936bd791 (T-A1-41, spec 2ea763d3), 832a1670 (refmodel).

spec/draft b59bf014..2ea763d3 (41144da8, 2ea763d3): two editorial rows (T-A1-41, T-B9-01) and their
CHANGELOG and traceability lines. The tree `product/spec` at tb 832a1670 is identical to spec 2ea763d3.
On origin: tb/v1.1 = 832a1670, spec/draft = 2ea763d3.

## Checks

- Token scan (r67/scan.py) of the whole diff. Hits:
  - the imported spec text, cleared in review 78;
  - product register numbers (TLM_PA_TEMP 0x0300, SENSOR_VALID 0x0307, 0x0203, 0x0231), which
    are the product's own map (B8);
  - test tokens (0x1111).
  None is a pin, a chip register or a HIS fact.
- Values:
  - P-SEN-4 5000 ms (997e688d) is tb's simulated set (encodings.py "P-SEN-4": 5_000, and the
    refmodel's encodings.rs, both cleared). The text calls it the build's value, which holds
    for the emu-keys build that is given this set. It is not a board fact.
  - The 3546 raw word for 150 W (223843d3) is from tb's simulated coupler law (sim_raw).
  - The PA current raw word 1200 (26cb0baf) is an injected test word. sim_raw gives no law for it.
  - 52.5 degC, T1 50 and T3 come from tb's simulated set and the spec's thresholds.
- T-B9-01: "byte 4 [4] (PLL locked)" and "byte 5 [0] (ADC0 overload)" are the product's
  High Priority status layout (B9, Table B9-1), following openHPSDR Protocol 2. They are not board
  wiring. Whether the build fills them is read from the record (status_fill); tb assumes nothing.
- 832a1670 refmodel: Mgmt::on_reset clears pending_reset and pending_address. This is spec A1.6a
  "Atomicity" behaviour of the product. No hardware is involved.
- Emulator mentions name only bench fixtures already cleared: emu_calibrate and emu_uncalibrate,
  sensor.set, power.cycle, the T/R lines at TX_TR, and a bias channel above 0. None carries a pin or
  bit map.
- No stock-firmware behaviour, no EEPROM calibration and no crystal value appear.

## Verdict

CLEARED, no findings.

Cleared heads: tb 832a1670, spec 2ea763d3.
