# HIS gate review 408: spec/draft 1b716f05..356bf43b

Verdict: **CLEARED**, no findings. 406 N1 is closed.
Cleared spec/draft head: 356bf43b.

## Range
- 1b716f05 is an ancestor of origin/spec/draft 356bf43b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+2 -2): analysis/r1.0-pr-checklist.md (section 5) and analysis/release-notes-r1.0-draft.md (section 6).
- Saved in .work/clean-room/r408/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **406 N1. Closed.** After the keying stop, both places now say: "Lifting the stop frees such an image only as far as this stop goes: each image set used to key a radio must still be gate-cleared for radio keying, and every set since 07d02618 is cleared for the emulator only (gate reviews 381 and 397)". That matches those two reviews' verdicts.
- **The stop as a whole** now reads in full:
  - nothing keys a radio for now;
  - 660a2a4e and every image before 306f8e5d never may;
  - images from 306f8e5d on may only after i4 and h5;
  - and only as image sets gate-cleared for radio keying.
- **Clean-room.** Status text. No stock behaviour.
