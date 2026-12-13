# HIS gate review 70: fw's local integration branch fw/v2-m1-int a6532c86

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250 before any push.
- Base: his/next 40d38eb1.
- Branch: fw/v2-m1-int a6532c86, local in g7250-fw-int and not on origin.
  - The ask said it merges fw/v2-m1 f3a1f370 with fw/v2-m3 736638d5 and fw/v2-m4 6da10fde,
    "all three already cleared".
  - The question: does anything beyond the cleared heads enter in the merge resolutions?
- The diffs are in `.work/clean-room/r70/`. Each merge's resolution was read with
  `git show --remerge-diff`.

## Scope and gap

I listed every commit in a6532c86 that is not reachable from the gate's cleared heads:
m1 54216138 (review 66), m3 736638d5 (review 69) and m4 6da10fde (review 68).

| Commit | What | Checked |
|---|---|---|
| c4f5fcfe, a611965d, 3337d2d9, f3a1f370 | **gap**: fw/v2-m1 54216138..f3a1f370, never sent to the gate before | full diff |
| 650777ff | merge of fw/v2-m3 1878dd3d | remerge diff |
| dcb7539e | merge of fw/v2-m4 6da10fde | remerge diff |
| a6532c86 | merge of fw/v2-m3 736638d5 | remerge diff (empty: a clean merge) |

So fw/v2-m1 f3a1f370 had not been cleared; the gate's last m1 head was 54216138. It is
checked here as the gap.

## fw/v2-m1 54216138..f3a1f370 (gap)

These are the T-A2 re-audit tests:
- T-A2-07: B's watchdog after a takeover;
- T-A2-08: session limits back to the persistent values;
- T-A2-10: identical pairs in the three copies;
- T-A2-13: notices to A's register destination;
- T-A2-14: takeover by a High Priority packet, or a run-bit restart;
- a layout guard that p2.rs's session events stay as regport's rig restates them.

Every hunk is inside `mod tests` or `forbidden.rs`. The value 0x0400_0000 is a test register
value, and the port 50007 is a test input. Nothing touches hardware. **Passes.**

## Merge resolutions

- **650777ff (m3 1878dd3d).** Every conflict is in a test file:
  - `forbidden.rs`: the duc_iq guard takes fw/v2-m3's call, `push_with(p, now, power)`, and
    checks there is one push.
  - `regmap.rs`: the T-B10-03 and T-B10-22 tests and their rig, which the automatic merge had
    doubled, are kept once. Each is still in a6532c86 exactly once.
  - `soak.rs`: T-B11-02 uses the shared `calibrated()`.
  - keypath tests.
- **dcb7539e (m4 6da10fde).** The resolutions:
  - `main.rs`: the RF-off drive write takes m4's layout. The code is the same on both sides:
    "PB14 goes low at the end of this sequence", already in both cleared heads (HIS 85).
  - `telemetry.rs`: m3's `mut s` combined with m4's `CAL.lock` and `P6.lock` (interrupts on
    for DRDY), as both sides had it.
  - `build.sh`: m4's emu-ddc0 marker check is kept.
  - `ddc.rs`: m4's packer test and m3's test name are both kept.
  - `ddc0_path.rs`: both sides' tests are kept.
- **a6532c86 (m3 736638d5).** A clean merge, so there is no resolution to check.

Every line of the resolutions is taken from one of the two parents or joins them. No new
pin, register, value or behaviour enters.

## Verdict

**CLEARED.** This includes the fw/v2-m1 gap 54216138..f3a1f370, which no review had covered
before. There are no findings. Nothing goes beyond his/next 40d38eb1 or comes from stock
firmware. Once a6532c86 is pushed unchanged, the cleared fw/v2-m1 head is f3a1f370, and
fw/v2-m1-int is cleared at a6532c86.
