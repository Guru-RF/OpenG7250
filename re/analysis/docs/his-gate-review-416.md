# HIS gate review 416: spec/draft 842a5163..3745f495

Verdict: **CLEARED**, no findings. 414 N2 is closed.
Cleared spec/draft head: 3745f495.

## Range
- 842a5163 is an ancestor of origin/spec/draft 3745f495. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -2): analysis/r1.0-pr-checklist.md (section 5, j3).
- Saved in .work/clean-room/r416/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **414 N2. Closed.** j3 now gives the measured figures with their bound:
  - at `KEYED_TIMEOUT` 500, RF off came up to 534.03 ms after the last packet, 24 ms over the 510 ms bound;
  - at 100, up to 132.82 ms, 23 ms over 110 ms.
- The arithmetic holds: 534.03 − 510 ≈ 24, and 132.82 − 110 ≈ 23. The mixed "24 to 33" is gone.
- **Clean-room.** Status text, our own measurement. No stock behaviour.
