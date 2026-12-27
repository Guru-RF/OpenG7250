# HIS gate review 412: spec/draft 356bf43b..d6109ea2, and tb's dc5afd49

Verdict: **CLEARED**, no findings. 411 F1 is closed, and with it **tb's dc5afd49 is cleared** as it stands.
Cleared spec/draft head: d6109ea2. Cleared tb/v1.1 head: dc5afd49, which brings in 270e6532 (cleared in 411).

## Range
- 356bf43b is an ancestor of origin/spec/draft d6109ea2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -1): spec/network-interface.md (the T-B6-09 row) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r412/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **411 F1. Closed.** After its 18 % clause, T-B6-09 now says:
  - the share applies with no DUC I&Q stream, and in the unarmed sub-run, where port 1029 is read only to the header (B10.7 item 3);
  - it does not apply in the armed sub-run, where port 1029 is read whole and the marks alone judge, with the share lost recorded as information (as T-B10-55; D36).
- **Editorial: I accept it as such, with the reason stated.** It narrows what the row's words required, so it is not a pure wording change. But the 18 % was derived from the sample-ready service's budget alone (0149 (a1); T-B6-09's own wording: "the share A3.10's budget leaves"). That derivation never covered the armed case, where 1029 is read whole. So "the same" over-reached there, and 654ad96f already stated the intent. No figure changes.
  - Keeping the share in the unarmed sub-run is consistent: reading 1029 only to its header adds little to the budget the 18 % came from.
- **tb's dc5afd49** (held in 411) matches the amended row: no share in T-B6-09's armed sub-run, the share kept with no DUC stream and in the unarmed sub-run, and share_info recording it as information. So it is cleared. tb's import of d6109ea2 follows; its code already matches the row.
- **Clean-room.** A test row's text. No stock behaviour.
