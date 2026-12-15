# HIS gate review 158: tb/v1.1 8f5335e1..ab249d67

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb/v1.1 8f5335e1 (review 154), so there is no gap. It is one
commit with no merge, by on8st, and the start is an ancestor of the end. Two files change:
testbench/testbench/t_emu_a3.py and testbench/unit/test_emu_a3_whole.py (+63 -10). On origin,
tb/v1.1 = ab249d67.

### tb ab249d67: T-A3-73's 150 W case holds the reading

- The 150 W case (above L) now sets the forward reading with sensor.set fwd_power_mw, while_keyed
  true and follow_drive false. That is the fixture cleared in review 157 (emu/bench eaf2e287).
- Reason given: under the old rule the reading follows the drive. The fw image steps the drive to
  0 after the REDUCE, the reading falls back inside L, and the UNKEY is rightly cancelled (Table
  A3-2). That is our own image's behaviour against the spec, not stock behaviour.
- The 50 W case (inside L) keeps the old rule.
- holds_while_keyed checks for follow_drive in the endpoint's fixture_options for sensor.set. If it
  is missing on an emulator, the 150 W half becomes a part that names the option. A non-emulator
  endpoint is taken to hold the reading as set.
- New units: the 150 W half is a part without the option; the hold sends follow_drive false with
  while_keyed and the 50 W call does not; holds_while_keyed for each case. openg7250 reports units
  1433 OK on the clean extract.

## Checks

- Bench-interface terms only: the fixture name, its fields (name, value, while_keyed,
  follow_drive), fixture_options, TX_STATE bits and Table A3-2. No pin, register, address or
  agent command form appears. The review 157 note is followed: tb does not use keyedhold or the
  model's method names.
- No spec import in the range. product/spec is unchanged.
- The fixture use matches the cleared emulator FIXTURES at eaf2e287: follow_drive false only with
  while_keyed true, and the option is listed in fixture_options.
- Token scan (r67/scan.py): one hit, the existing word "bias" in a docstring line moved by the
  change. It is the bench's hw.trace term used before. Commit message: no hits.
- Observation, not a finding: the commit message ends at "units" with the count left out. The count
  comes from openg7250's report only.

## Verdict

CLEARED, no findings. The cleared head is now tb/v1.1 ab249d67. Open: nothing.
