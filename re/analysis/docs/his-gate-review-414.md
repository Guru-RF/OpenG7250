# HIS gate review 414: spec/draft d6109ea2..b4666a4e

Verdict: **CLEARED**, no findings. Two notes (N1, N2) on wording.
Cleared spec/draft head: b4666a4e.

## Range
- d6109ea2 is an ancestor of origin/spec/draft b4666a4e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+10): analysis/r1.0-pr-checklist.md (section 5).
- Saved in .work/clean-room/r414/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **A new open item** after the keying stop lists the remaining conditions:
  - j3, the late keyed timeout, with its suspected cause: port 1027 left unread, itself a breach of B2.3's read bound;
  - j4, SEND before `t_rf_off` from RF off taking effect, because the RF-gone clock started before the drive's 0 and the FPGA RF off. It cites A3.9a item 1 and B10.5's "unkeyed", and says fw-m4's fix is written and will be cited once pushed;
  - j1 and j2, the full T-A3-81 and T-A3-13 on cd323efe.
- These match my j-list as openg7250 routed it. Writing that j3's cause is itself a B2.3 breach is right, and keeps the item from being closed by a timeout patch alone.
- **Clean-room.** Status text. No stock behaviour.

## Notes
- **N1. j5 and j6 are not in the list.** The item is headed "the gate's j1 to j6", but lists only j1 to j4.
  - j5, a set gate-cleared for radio keying, is covered by 408's sentence ("each image set used to key a radio must still be gate-cleared for radio keying").
  - j6, ON8ST's word to lift the stop, is not written anywhere.
  - Add both as lines, or point to 408's sentence and write j6 in.
- **N2. "Late by up to 24 to 33 ms" mixes two references.**
  - emu measured up to 534 ms at `KEYED_TIMEOUT` 500 and up to 133 ms at 100.
  - Against `KEYED_TIMEOUT` + 10 (510 and 110) that is 24 and 23 ms late. Against `KEYED_TIMEOUT` it is 34 and 33.
  - Write the measured figures with their bound: "up to 534 ms at 500 and 133 ms at 100, against 510 and 110".
