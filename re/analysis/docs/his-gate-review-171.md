# HIS gate review 171

- Range: fw/v2-m4 01b06310..60ba7743 (two commits, no merges). 01b06310 is an ancestor of 60ba7743.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** One observation, O1, on how far the chain bound reaches. Cleared fw/v2-m4 head 60ba7743.

## Logs

Logs are in fw-m4's .work/logs: rgate-test-8d74f1fb.log and rgate-test-60ba7743.log. Each has:

- "test result: ok" ×285 and "test result: FAILED" ×0;
- FULL-LINE-OK;
- "rgate: ended DONE code 0";
- the ==COMMIT== line with the full id;
- "rgate-job: og7250 at <id>".

## 8d74f1fb: SHA-256 in sha2's compact software form

- This is a build cfg only (`sha2_backend = "soft"`, `sha2_backend_soft = "compact"`), set the same way for the board and for host builds.
- The digests are the same. Host tests check the FIPS 180 known answers and the RFC 4231 HMAC case. Both are public standards.
- There is no hardware content and no change to the protocol or the interfaces. Nothing on a stream or a bound path hashes.
- The longer image check of an update runs with no session, within the 2 s watchdog.

## 60ba7743: a new reading for the limits at every safety tick

### What changes

- limits_step now takes `telemetry::fresh`, which converts the five channels at every call.
  - It publishes the reading only when the published one is SENSOR_READ_MS (10 ms) old, so the published cadence stays as it was.
  - Before, `latest` converted only every 10 ms, so a Table A3-2 crossing could wait up to about 17 ms for its action.
- `SAFETY_TICK_DUE_US` goes from 2.5 ms to 2 ms.
- A layout guard (forbidden.rs) keeps `fresh` called only from limits_step. It also keeps the sample on `fresh` and the registers on `latest`.

### The chain bound (stop_bound.rs, `limits_chain_worst_us`)

The model's timeline is:

- the due time is measured from the end of the last safety tick;
- then the longest stretch before a check (a DDC0 slot);
- then a check;
- then tick_key, then tick_limits with the sample near its start and the action at its end.

This matches the code: `P2::safety_tick_due` measures from `safety_tick_us`, "when the safety tick last ended" (p2.rs).

The period is 2000 + 2964 + 100 + 884 + 555 + 200 = 6703 µs. The worst case is a crossing just after one tick's sample, acted on at the end of the next tick_limits: 6703 + 555 + 200 = **7458 µs**. I re-derived this and the commit's figure agrees.

- Adding the 200 µs of conversions to the 555 µs of tick_limits measured with 10 ms reads is conservative.
- The pass's own tick sites only add ticks, so they can only shorten the gap.
- The test also shows that the old 10 ms cadence goes over 10 ms. That confirms the fault was real and that the fix addresses it.

### Interfaces

Nothing on the interfaces changes.

- The TLM_* registers, the status packet's sensor words and SENSORS_RAW still take the published reading at its 10 ms cadence (B9.4). When the two readings differ, limits_input runs a second time for the registers.
- tlm_desc's period is unchanged.
- The ADC1 channels, their pins (HIS 85, VERIFIED) and the sample time (CYCLES64_5, already in 01b06310) are unchanged. Only how often the channels are converted changes.
  - HIS 85 sets no limit on the conversion rate, and converting more often needs no new hardware fact.
- A limit may now act on a reading that was never published to TLM. The spec asks for the action within 10 ms, not for the reading to be published, so this is allowed.
- No stock-firmware sequence, timing or value is used. The step times come from our own fw on the emulator.

### O1 (observation, not a finding)

- The 7458 µs is a bound only over emu's step maxima on 2a89969e, and the emulator's times are lower bounds (no wait states). The commit says so.
- For the radio, the 10 ms of A3.10 is shown only by T-A3-81 on the radio day. Until then, 7.5 ms is an emulator figure (at most MEDIUM for the radio), not a radio bound.
- The test fixes the step maxima as numbers. If a later change makes any stretch longer, the bound stops holding while the test still passes. The DDC0 slot of 2964 µs is the largest term.
- Suggestion for fw-m4: when emu's rerun on a new head gives new maxima, update the numbers in `limits_chain_worst_us`.

## Scans

- The token scan of `git diff 01b06310 60ba7743` gives 9 lines: ADC, ADC1, register, published. All are existing fw terms. HIS 85 clears ADC1.
- The commit-message scan hits ADC1, ADC and register: the same terms.
- No crystal, clock or EEPROM content, and no local paths.

## Safety (0023, 0025)

- The fix makes a safety reaction tighter: the worst case goes from about 17 ms to 7.5 ms on the emulator.
- The safety tick runs more often, and tick_key's end_if_link_down (review 166 F1) is unchanged.
- The cost to DUC throughput is a performance matter (fw-m4's items 2 to 4), not a safety one. The keyed DUC targets tighten to 110 and 50 µs, as the tests model.
