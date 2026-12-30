# HIS gate review 573: spec/draft 9686ae02..32b32083 (a failed sensor reader is detection at once)

Verdict: **CLEARED**, no findings, one note (pre-existing). Cleared spec/draft head: 32b32083.

## Range
- 9686ae02 is an ancestor of origin/spec/draft 32b32083. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -3): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r573/.

## Scans
- Diff token scan: no hits. Message scan: ADC (a generic part name; HIS 85 names ADC1 already).
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 610 ids, trace 0, regmap 0, scan clean. No new id.

## Content
- **Table A3-2 "Sensor plausibility".** "Missing" now includes a failure of the reader itself that the firmware detects. The example given is an ADC conversion that does not end, so that no word of that reader can come.
  - Every listed sensor that reader serves is then missing from that detection, at once, not from the end of its detection time.
  - One fault code (SENSOR_IMPLAUSIBLE, 9, class 2), not one per sensor.
  - Judged once tx bit 4 = 1, as before.
- **A3.9a item 1b.** "A failed reader detected as such is detection at once." The 10 ms from detection then applies.
- **T-A3-66** gains the reference-model case:
  - with bit 4 = 1, the fault within 10 ms of the detection, before P-SEN-2's detection time has passed since the last word;
  - with bit 4 = 0, none.
- **CHANGELOG** under Editorial, with the source named.
- This is a behaviour requirement on our own firmware, with no hardware value and no stock behaviour. It gives fw-m4's C its spec basis: the fault at once, not 3 s late.
- **spec's answer on refusing every key while the reader has failed with bit 4 = 0 (no fault):** lawful without a change.
  - A3.1a lists conditions a key needs, not that a key must follow.
  - A refusal that is not latched is allowed.
  - Release and emulator builds already refuse every arm with bit 4 = 0 (NOT_CALIBRATED, T-B10-41).
  - The measurement build is the one that keys with bit 4 = 0, under its flag, and there refusing a key with no readings is right.
  - I agree. fw logging the refusal (A1.7) is a good firmware choice.

## N1 (pre-existing): no general fail-closed rule for a limit's inputs
- The plausibility row judges only sensors P-SEN-2 lists ("a sensor it does not list has no range and is not judged"). The SWR, forward, supply, current and RF-while-not-keyed rows say what to do above or below their thresholds, but not what to do when their input cannot be read.
- So a calibration set whose P-SEN-2 left out, say, forward and reflected power would let a failed reader turn the SWR row off with nothing in the spec against it. That is the fail-open fw-m4 found in code, now possible by spec.
- One sentence in A3.9a (or above Table A3-2) would close it: while armed or keyed, a Table A3-2 row whose input cannot be read (its reader failed, or its value unknown for any reason other than the build not being calibrated) acts as tripped (UNKEY, the next key refused), whether or not P-SEN-2 lists that sensor.
- fw-m4's C already does this in every build. The spec should require it, so a later firmware cannot drop it. For spec's next commit; not blocking this one.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
