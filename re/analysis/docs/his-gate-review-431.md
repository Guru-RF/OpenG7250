# HIS gate review 431: spec/draft dfb18728..cf351edf (with 430)

Verdict: **CLEARED**, no findings. 430 F1 is closed.
Cleared spec/draft head: cf351edf (31e27d27..cf351edf).

## Range
- dfb18728 is an ancestor of origin/spec/draft cf351edf. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -2): analysis/r1.0-pr-checklist.md.
- Saved in .work/clean-room/r431/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "HIS 40", the cleared HIS name.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **430 F1. Closed.** The T-B11-18 overrun item now gives the test method as the reason:
  - the emulator's send-success-then-drop is "a loss no firmware can see or count";
  - a forced overrun must signal its refusal, which the image counts (HIS 40);
  - "Whether the real chip can drop a frame after send-success is not known (HIS 40)", as HIS 40 has it;
  - the emulator's timeout is labelled as emu's.
- The rest is as reviewed in 430: not a firmware finding, open until a rerun shows `rx_lost` rising by exactly the packets skipped (B11.7, Table M-6).
- Read whole from 31e27d27, the item states no chip fact beyond HIS 40.

## Clean-room
No stock behaviour.
