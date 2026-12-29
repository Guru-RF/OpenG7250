# HIS gate review 537: tb/v1.1 1609032a..ae6b8f4c (T-A3-11's break-in case, information)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: ae6b8f4c.

## Range
- 1609032a (cleared in 534) is an ancestor of origin/tb/v1.1 ae6b8f4c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+24 -2): testbench/t_m3_caps.py.
- Saved in .work/clean-room/r537/.
- **Units:** I ran the full discover on a detached checkout of ae6b8f4c, since removed: 2149 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** the hang-delay `ctx.eq`, kept word for word with its value held in `ts_hang`, and the single element idle, split in two halves with the reading between. Nothing loosened.

## Content
- One new line, "information (not judged)" with `True`. It names:
  - TX_STATE's unkey reason at the hang delay's end;
  - halfway through the next element: TX_STATE (keyed, unkey reason, limit id), TX_ARM_STATE (state, drop reason), LIMIT_STATUS and FAULT_CODE;
  - the drive words seen.
- No judgement changed.
- The element's total time is still `EMU_ELEMENT_S` (0.4 s, under the CWX key-down cap of 1 s).
- `cap_checks`' third claim still needs words in the next transmission (`bool(w3) and min(w3) >= first`). An image that puts no RF on for it fails honestly. It is not passed vacuously.

## For the keying list
As openg7250 reports, the next CW press after the hang delay got no RF at all on 987f7d80 and e7793681. So **item 7 fails on both**, and it is open on 040ac513 until its run shows otherwise.

The new readings are what places it:
- an unkey reason or a drop reason left set;
- a limit still latched;
- a fault.

Placing it is fw-m4's, from the readings on 040ac513's run. If the image holds the next transmission back on purpose, that needs its spec ground named (B10.5a, A3-2). A cap that should have cleared, but is still held, is a firmware fault for item 7.

## Clean-room
Judging code. No stock behaviour.
