# HIS gate review 344: spec/draft b467302b..4bdad691

Verdict: **CLEARED**, no findings. 343 N1 and N2 are closed.
Cleared spec/draft head: 4bdad691.

## Range
- b467302b is an ancestor of origin/spec/draft 4bdad691. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: analysis/measurement-protocols.md (0.3's receiver row, +1 -1) and analysis/operator-instruction-p-sen-3-leakage.md (+2 -1).
- Saved in .work/clean-room/r344/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **343 N1.** 0.3's row now gives +10 dBm only "in theory" with the front-end amplifier off. It adds the documentation's warning that a software or user error could enable the amplifier and cause permanent damage, and names −5 dBm as the working limit. This matches [HACKRF-DOC] as I checked it against the page in 343. Closed.
  - Nit, not raised: the row now has "so" twice in a row ("so −5 dBm is the working limit ..., so 100 W through 60 dB ..."). It is clumsy but the meaning is clear.
- **343 N2.** The instruction now says the preconditions keep the bare-port HackRF below −5 dBm, because a key would pass it before any stop could act, and that the −20 dBm stop only catches an unexpected signal early. Closed.
- **Clean-room.** Equipment wording only. There is no hardware fact about the radio and no stock behaviour.
