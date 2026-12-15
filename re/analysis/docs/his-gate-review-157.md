# HIS gate review 157: emu/bench cefa4971..eaf2e287

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head emu/bench cefa4971 (review 141), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. All 8 files are under
re/emu (+165 -27). On origin, emu/bench = eaf2e287.

### emu eaf2e287: sensor.set follow_drive false

- sensor.set takes follow_drive (bool, default true). It may be false only with while_keyed true.
- With follow_drive false the raw value reads while RF is held: key.log's key 1, a bias output
  above 0, and no RF-off word read since the key latch, whatever the drive. It falls back to 0 at
  the first of key 0, bias 0 or an RF-off word read, so a held level never reads while not keyed.
- follow_drive true keeps the while_keyed rule of 5fe3836b, which also needs the drive above 0.
- Refusals: follow_drive not a bool; follow_drive false without while_keyed true.
- fixture_options lists follow_drive for sensor.set.
- The agent's adcraw takes keyed or keyedhold and refuses anything else. RfState reports rf_held.
  The ADC model adds SetChannelRawKeyedHold and SetRfHeldProbe. With no probe, a held value reads 0.
- Purpose: an emulated fault case for T-A3-73, power that does not follow the drive. This is a
  bench fixture, not a claim about the radio.
- Checked by sensor_set_check and rf_on_check, in m1_smoke. openg7250 reports smoke p30 ALL PASS,
  95 ok, runner self-check 67 pass and 3 skip, and T-EMU-61 alone 5 of 5 pass.

## Checks

- Every file is under re/emu. Emulator behaviour stays out of the HIS. No HIS statement changes.
- The new state is built only from terms the emulator already used: key.log's key, a bias output
  above 0, the drive, and the RF-off word read. No new hardware fact, register value or stock
  sequence is introduced.
- The bench-facing text (FIXTURES, PRODUCT-RUNNER, fixture_options) names no address or pin.
- Token scan (r67/scan.py) hits are all in the two checks:
  - the ADC1 data register address 0x40022040, which sensor_raw_check and sensor_set_check
    already read at cefa4971;
  - the agent and PA plant monitor commands.
  Commit message hits are bias, latch, ADC, DMA and 0x1B58 (7000, the test value). They are all
  emulator terms on the RE side.
- Safety under 0023 and 0025: the held level cannot read while not keyed. Key 0, bias 0 or an
  RF-off read ends it, so the fixture cannot show forward power on an unkeyed radio.

## Note for tb

When tb uses follow_drive, it should use the fixture's name and fields only, and describe the case
as power that does not follow the drive. It should not copy the agent's command form (keyedhold)
or the model's method names.

## Verdict

CLEARED, no findings. The cleared head is now emu/bench eaf2e287. Open: nothing.
