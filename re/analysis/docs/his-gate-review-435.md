# HIS gate review 435: spec/draft 7920c03a..207b738d

Verdict: **CLEARED as a step**, no findings of its own. It closes 433 F1 item 2 (the release notes' P-RF-3 row). The cleared spec/draft head stays cf351edf while 433 F1 items 1, 3 and 4 and F2 are open (spec's next commit, says openg7250).

## Range
- 7920c03a is an ancestor of origin/spec/draft 207b738d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+13 -11): analysis/r1.0-pr-checklist.md and analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r435/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The checklist's section 1** reads 0001 to 0153 accepted. 0153 (a) on 2026-12-27 is named with what it changes. The 1.2 items read 0122 to 0153, with 0153 added on 2026-12-27.
- **The release notes' section 2** lists 0153 (a) as a second requirement change beside 0152 (b1). It is stated as in A3.9a item 3 and B10.5: `t_rf_off` + `t_step` + `t_settle` from the later of the edge and the unkey, `t_step` 1 ms, `t_rf_off` + `t_settle` ≤ 97.75 ms.
- **Section 3's P-RF-3 row** reads 97.75 ms (B10.5; 0153). That closes 433 F1 item 2.
- **Section 6's 1.2 line** reads 0122 to 0153.
- **One link for F2.** The notes say r1.0 implements spec 1.2, which now holds 0153, while fw/v2-m4 still implements 98.75 ms. F2's checklist item closes that gap. Until then the notes are ahead of the code, which F2 tracks. Not a separate finding.

## Clean-room
Status and release text. No stock behaviour.
