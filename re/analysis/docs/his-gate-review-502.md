# HIS gate review 502: tb/v1.1 dbad425d..16a8bf9e

Verdict: **CLEARED**, no findings. Diagnostics only, no verdict changes.
Cleared tb/v1.1 head: 16a8bf9e.

## Range
- dbad425d (cleared in 501) is an ancestor of origin/tb/v1.1 16a8bf9e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+49 -3): testbench/t_b10_more.py, t_emu_b10.py and unit/test_b10_51_hang.py.
- Saved in .work/clean-room/r502/.
- **Units:** I ran the full discover on a detached checkout of 16a8bf9e, since removed: 2118 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.
- No `ctx.check`, `ctx.eq`, part or `no_pass` is added.

## Content
- **T-B10-51's break-in-clear PTT case** now takes the release's arrival at port 1027 from key.log (the hp entry with the PTT bit cleared), with the bench's own mark beside it in the detail. That is the radio's time, not the bench's, as for every other timing.
- **T-B10-32's detail** names the underrun time's source, and from rf.log RF enabled's time after the key and the unkey's time after RF enabled.
- Both serve fw-m4's placement on 73a8d45a. emu's detail showed the release arriving at +18.8 ms against the bench's planned 5.4 ms, so the radio's arrival is the right reference.

## Clean-room
Judging code. No stock behaviour.
