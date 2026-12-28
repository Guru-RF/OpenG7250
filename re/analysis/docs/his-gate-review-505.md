# HIS gate review 505: spec/draft 2ba134a1..75fc30f7

Verdict: **CLEARED**, no findings. 504 N1 is closed.
Cleared spec/draft head: 75fc30f7.

## Range
- 2ba134a1 is an ancestor of origin/spec/draft 75fc30f7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6 -2): spec/network-interface.md (A3.9a item 4) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r505/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "HIS-07", the open question's id.
- stock, V1.0.1, V2.0.1, factory: 0.

## 504 N1, closed
A3.9a item 4 adds: "a relay commanded inside that settle is commanded back only after its own settle, unless HIS-07 allows a relay to be commanded again before it has settled (as item 3a), since no RF is present in that window this is the relay's rating, not hot switching".

- That is the wait 504 asked for.
- It ties to item 3a's existing rule and to HIS-07's open question, and the firmware has `recommand_before_settled` for it.
- It states rightly that the risk is the relay's own rating.
- fw-m4's answer on whether the image's give-up honours it decides whether 73a8d45a needs a fix.

## Clean-room
Spec text. No stock behaviour.
