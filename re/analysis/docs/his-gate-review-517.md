# HIS gate review 517: tb/v1.1 3f6a71e2..6c9e4f16 (T-A3-76's lag reference)

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 6c9e4f16.

## Range
- 3f6a71e2 (cleared in 516) is an ancestor of origin/tb/v1.1 6c9e4f16. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+47 -4): testbench/t_emu_a3.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r517/.
- **Units:** I ran the full discover on a detached checkout of 6c9e4f16, since removed: 2136 tests OK.

## Scans
- Diff token scan: "DAC", the product's term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
T-A3-76's lag check now takes RF off:
1. first from key.log's rf list, the image's own RF-off moments, judged against `t_step` plainly;
2. else the FPGA's TX-off write where traced;
3. else the drive DAC's 0, which on the emulator keying build is the image's RF off itself, early by microseconds (fw-m4), judged against `t_step` + 50 µs (`DAC0_MARGIN_US`).

Beyond that it is a **fail**, and the detail counts the unkeys over it. The source is named in every detail.

- **The margin is bounded and stated,** so it cannot hide a real lag. emu's 0b86cc4f data still reads a fail: 2.33 ms, about 140 of 1005 unkeys over the limit.
- **That matches openg7250's ruling:** the DAC-0 reference's overrun stays a fail, not a part, which I agreed with.
- **50 µs is within** the release notes' 20 to 50 µs between the drive's 0 and the FPGA write in a release (spec 4.6). It is generous for the emulator build, where the write is a no-op, but small against `t_step` and the 2.33 ms found.

## Clean-room
Judging code. No stock behaviour.
