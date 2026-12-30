# HIS gate review 545: spec/draft cfd6d679..c2e818df (544 F1 and N1)

Verdict: **CLEARED**, no findings. 544 F1 and N1 are closed. Cleared spec/draft head: c2e818df, which clears cfd6d679..c2e818df as a whole.

## Range
- cfd6d679 is an ancestor of origin/spec/draft c2e818df. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -5): CHANGELOG.md and network-interface.md (A3.10).
- spec's rv: lint 0 findings, 609 ids, trace 0, scan clean.
- Saved in .work/clean-room/r545/.

## Scans
- Diff token scan: no hits beyond the A3.10 line. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. No asserts removed.

## Content
- **544 F1 (option (1)):** "at least 20 %" is gone. In a storm, thread mode keeps "a share of each millisecond", and the share is "a firmware figure, not a spec figure, judged by the storm-at-floor run". The 750 µs cap stays a firmware design value under A3.10. No figure is left that the worst known form (535 N1, 900 µs blocks) fails to meet. The judgement is left to emu's run.
- **544 N1:** the CHANGELOG line now ends "the gate's choice (a), review 535; reviewed in 544, F1: no per-ms floor stated". The "Held for gate review 535" sentence is gone.
- The rest of the paragraph (the budget counting the sample service, the second count, and the 987f7d80 cause) is unchanged from 544, where I found it right.

## Clean-room
Spec text on our own firmware's design. No stock behaviour.
