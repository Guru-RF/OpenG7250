# HIS gate review 481: tb/v1.1 5179cf8d..3baf620f

Verdict: **CLEARED**, no findings. Information only, no verdict changes.
Cleared tb/v1.1 head: 3baf620f.

## Range
- 5179cf8d is an ancestor of origin/tb/v1.1 3baf620f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+131 -2): testbench/t_0142.py, t_rx_loss.py and unit/test_b11_18_diag.py.
- Saved in .work/clean-room/r481/.
- **Units:** I ran the full discover on a detached checkout of 3baf620f, since removed: 2072 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- Beside each hw.trace drdy_late, T-B11-18 (`diag_lines`) and T-B10-55 (new `drdy_late_info`, over the whole trace) say whether a console line's output fell within 1 ms before the late edge.
  - The console line comes from console.log, last boot, on hw.trace's clock: `t_first_us` to `t_us`, else `t_us` less (len + 2) × 86.8 µs.
  - Each gets its kind (net, load, other) and a count per kind.
  - Where console.log is not offered, it says "no console.log here".
- Every new `ctx.check` is "information (not judged)", True. No part or `no_pass` is added, so no verdict changes.
- This serves emu's and fw-m4's tracing of the late DRDY services to the console's PRIMASK section.

## Noted for what comes next (not in this range)
- **fw-m4's console fix 73a8d45a** (local, full line queued), with the three PRIMASK answers I asked for, comes after emu's pc-hooks evidence. I will review it with those answers.
- **spec's draft masked-section MUST for A3.10** (local 9c830ee0) is put to ON8ST as a decision. I will review its text when it is pushed, for traceability and for what bound it sets against the safety reactions.

## Clean-room
Diagnostic text on our own logs. No stock behaviour.
