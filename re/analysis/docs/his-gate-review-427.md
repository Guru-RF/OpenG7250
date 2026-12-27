# HIS gate review 427: spec/draft 3a5b78cc..610db33d

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 610db33d.

## Range
- 3a5b78cc is an ancestor of origin/spec/draft 610db33d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -2): analysis/r1.0-pr-checklist.md (section 5, j3 and j4).
- Saved in .work/clean-room/r427/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **j3** adds that fw/v2-m1 0cec9687 (426) makes the safety tick due at the keyed timeout's own time, so the unkey comes within a check's stretch of `KEYED_TIMEOUT` from the last acted packet. j3 stays open as before. That matches 426.
- **j4** now reads "fixed in fw/v2-m1 5886a726 (gate review 426): RF gone counts from after the RF off's writes return; open until the j5 set's run shows it". The fix is cited by its pushed, cleared id, as with 377 N1's lesson, and the item stays open until a run on the keying set shows it.
- **openg7250's note for spec's next commit** is right: with tb's arrival judging in (e7d50bef, 419), j3's remaining condition is j1 plus the j5 set's full T-A3-81, judged from arrival, with no unjudged trials (425).
- **Clean-room.** Status text, cleared commit ids. No stock behaviour.
