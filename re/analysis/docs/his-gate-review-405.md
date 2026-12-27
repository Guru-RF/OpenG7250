# HIS gate review 405: spec/draft d804ae62..654ad96f

Verdict: **CLEARED**, no findings. "Editorial" is right. One note (N1).
Cleared spec/draft head: 654ad96f.

## Range
- d804ae62 is an ancestor of origin/spec/draft 654ad96f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6 -1): spec/network-interface.md (the T-B10-55 row) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r405/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Is it editorial?
Yes.
- **What the row said before.** T-B10-55 already read "before the key and after the resume DDC0 at 192 ksps is judged by **the marks** of T-B6-09 (0149 (a1)): every rise of `rx_lost` or `rx_late` is matched by skips with byte 30 bit [0], never by the pause's skip".
  - It took T-B6-09's marks, and spelled out which ones.
  - It did not take T-B6-09's other clause, "the loss stays within the share … at most 18 %". That share is a bound on the amount of loss, not a mark.
- **Where the 18 % comes from.** T-B6-09 derives it from the sample-ready service's budget alone (0149 (a1): 1 − 500/600.6 ≈ 16.7 %, with margin), that is, DDC0 with no DUC stream. Beside an armed DUC stream, port 1029 is read whole (B10.7 item 3), so that derivation does not hold there.
- So applying 18 % in T-B10-55 was tb's reading, as spec says. The new text names the boundary the row already had. No figure changes and no requirement moves. The CHANGELOG entry is editorial.

## Note
- **N1. Beside an armed DUC stream, DDC0's loss now has no bound at all.**
  - With the 18 % set aside there, nothing bounds DDC0's loss at 192 ksps beside an armed DUC stream except that every loss is counted and marked (D36).
  - emu measured 20.5 to 21.4 % on 660a2a4e, 07d02618 and cd323efe. That is honest under D36, and no safety question.
  - A host or an operator would want to know it. The release notes should state it as a known limit of r1.0: DDC0 at 192 ksps beside an armed DUC stream loses about a fifth of its samples, each loss marked. If spec wants a bound there later, that would be a decision, not an edit.
