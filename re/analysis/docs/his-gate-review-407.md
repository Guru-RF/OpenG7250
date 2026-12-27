# HIS gate review 407: spec/draft 5168556e..1b716f05

Verdict: **CLEARED**, no findings. 405 N1 is closed.
Cleared spec/draft head: 1b716f05.

## Range
- 5168556e is an ancestor of origin/spec/draft 1b716f05. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6 -1): analysis/release-notes-r1.0-draft.md (section 4.1 and its status line).
- Saved in .work/clean-room/r407/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **405 N1. Closed.** Release notes 4.1, "On every unit", now states the known limit:
  - beside an armed DUC stream (TX armed, unkeyed, the owner streaming, port 1029 read whole, B10.7 item 3), DDC0 at 192 ksps loses about a fifth of its samples;
  - the figure is 20.5 to 21.4 % on the emulator, on three images (660a2a4e, 07d02618, cd323efe; T-B10-55);
  - each loss is counted and marked (D36);
  - no bound applies there (T-B6-09's 18 % is for DDC0 with no DUC stream, 654ad96f), and a bound later would be a decision.

  The status line names the update.
- **"On the emulator"** marks the figure for what it is. As with the spec's other emulator counts, the radio's slower steps may make it worse, never better; 4.1 can say so when the radio has measured it.
- **Clean-room.** Release-note text on our own measurement. No stock behaviour.
- 406 N1, each set to be gate-cleared for radio keying, comes in spec's next commit, as openg7250 says.
