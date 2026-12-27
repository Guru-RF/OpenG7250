# HIS gate review 491: tb/v1.1 c477c499..9fef2f99

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 9fef2f99.

## Range
- c477c499 (cleared in 488) is an ancestor of origin/tb/v1.1 9fef2f99. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+41 -26): testbench/emu_sensors.py, t_m3_caps.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r491/.
- **Units:** I ran the full discover on a detached checkout of 9fef2f99, since removed: 2091 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "adc", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **adc_raw entries are matched by emu's channel numbers:** supply 1, forward 2, reverse 3, PA current 4, PA temperature 5. A `signal` field is used where present, else the value.
  - These are the emulator runner's own index (`SENSOR_RAW_INPUTS`, emu 27 Dec), not the board's ADC channels.
  - A bench term, so no hardware detail reaches the product side.
- **An adc_raw entry is now named as the moment the word was applied,** with the image's conversion following within its sampling period. This is in every detail and limit that uses it (T-A3-02's rows and the held-over-L case).
  - Since the image reads the word up to one sampling period later, a reaction timed from the moment of applying includes that period.
  - That is the strict side. 488 timed from "the first read", and nothing is loosened.
- **T-A3-22:** a clear applied `t_blank` or more after RF's end is a part, not a verdict. Consistent with 488, which already made it a part with `no_pass`.
- `pa_dac` is unchanged.

## Clean-room
Judging code, with the emulator's own channel index. No stock behaviour.
