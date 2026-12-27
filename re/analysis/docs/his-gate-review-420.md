# HIS gate review 420: spec/draft c072ecc3..cb7bf254

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: cb7bf254.

## Range
- c072ecc3 is an ancestor of origin/spec/draft cb7bf254. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+2 -2): analysis/release-notes-r1.0-draft.md (section 6 and its status line).
- Saved in .work/clean-room/r420/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The removed line is the old paragraph, replaced.

## Content
- **T-A3-81 (a)** is now judged from the last datagram taken into port 1027 (B10.5, c2232be0; tb e7d50bef, my 419).
  - On 07d02618, the 37 covered trials at 500 ms unkey 500.25 to 502.09 ms after it. The bench's delivery lag of 18.8 to 40.0 ms explains the earlier 534 ms. That matches emu's k2 as relayed.
  - The 100 ms case is rightly not claimed. It rests on cd323efe's full run (j1), as agreed.
- **T-B11-18's two extra rx_late on cd323efe:** two single missed grid points, with the core in or just past the executor's idle wait at the edge. emu's self-check shows the model's WFE wake is prompt (40000 of 40000). The cause is under study, either the image's path between wake and read or the emulator, and fw-m4 notes a CSleep wake takes under 0.5 µs on the radio.
  - Leaving the cause open is right. B11.7 counts each loss, so the radio reports them honestly either way.
- "Nothing of this is claimed as counted": right.
- **Clean-room.** Status text on our own measurements. No stock behaviour.
