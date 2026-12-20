# HIS gate review 181

- Range: fw/v2-m4 655ceb75..13c87bad (one commit, no merges). 655ceb75 is an ancestor of 13c87bad.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared fw/v2-m4 head 13c87bad.

## Log

fw-m4's rgate-test-13c87bad.log has:

- "test result: ok" ×285 and "test result: FAILED" ×0;
- FULL-LINE-OK;
- "rgate: ended DONE code 0";
- "==COMMIT== 13c87bad...";
- "rgate-job: og7250 at 13c87bad".

## The commit (item D)

### Before

limits_step built the laws in force (`SensorCal`, 264 bytes) at every safety tick and copied them twice by value. It also converted each reading twice.

### Now

- The laws are kept, and used by reference, against two keys: the calibration generation of review 178, which every write of CAL or P6 bumps, and the band.
- They are rebuilt only when the calibration or the band changes.
- Where the laws follow the reading (`sensor_cal_follows_reading`: several P-SEN-1 sets and no band), they are built per reading as before. Both the fresh reading and the published one get their own laws.
- `limits_input_cal` computes `values()` once per reading, for the sample and the registers both.

### Inputs to the laws

`sensor_cal_in_force` reads only CAL, P6, the band and, where the laws follow it, the reading.

- CAL and P6 writes bump the generation.
- The band is part of the key.
- The reading case is never cached.

So a kept set of laws cannot be stale. Calibration writes and limits_step both run on the net task's executor (ThreadMutex), so there is no race.

### Tests

- The calset host test shows the new path equal to the old one over random readings, with no calibration, with one and with four P-SEN-1 sets, and across five bands. It covers both the sample and the registers.
- The layout guard keeps the sample on the fresh reading and the registers on the published one, as review 171 required.

### Interfaces and hardware

- The registers, status words and their cadence are unchanged.
- No ADC, pin or bus changes.
- The "disassembly" in the commit message is of our own image (`__aeabi_memcpy4` of 0x108 = 264 bytes), not of stock firmware.

## Scans

- The token scan of `git diff 655ceb75 13c87bad` gives 10 lines: the words registers, `Registers::from_reading` and `limits_input_cal`, and a test seed. All are fw-internal.
- The commit-message scan hits 0x108 (the SensorCal size), register or Register, and SPI6 twice (item 3's transfer, cleared in review 174).
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

- The limits get the same sample as before, from the fresh reading, through laws that cannot be stale. The host test shows the two paths equal.
- No limit, keying or ending path changes.
