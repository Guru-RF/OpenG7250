# HIS gate review 434: spec/draft bc907afc..7920c03a

Verdict: **CLEARED as a step**, no findings of its own. It closes 433 F1 item 5 (the handover row). The cleared spec/draft head stays cf351edf: bc907afc (433) still has F1 items 1 to 4 and F2 open, and this range builds on it. When those close, the range from cf351edf clears whole.

## Range
- bc907afc is an ancestor of origin/spec/draft 7920c03a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+15 -13): product-handover.md, design-note.md, analysis/spec-1.2-version-note-draft.md.
- Saved in .work/clean-room/r434/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **product-handover.md** gets a 0153 row: "accepted (2026-12-27, (a): `t_step` 1 ms, the budget 97.75 ms)". The numbers now read 0001 to 0153, and 0122 to 0153 between 2026-12-06 and 2026-12-27.
  - This closes 433 F1 item 5. The budget named in the row carries the guard with it: Annex P mode 1 is 97.75 ms − `t_settle`. So 0123's row may keep its own text.
- **design-note.md** reads 0001 to 0153, with 0129 to 0153 from 2026-12-09 to 2026-12-27 and 0153 (a) on 2026-12-27.
- **The spec 1.2 version note draft** reads 0122 to 0153, 32 accepted decisions (0122 to 0153 is 32, the count holds), to 2026-12-27, and "Applies decisions 0001 to 0153". Its table gets the 0153 row.
- **Still open from 433:**
  - F1 items 1 to 4: radio-day-checklist:126, release-notes-r1.0-draft:160, his-open-questions-order:41, open-questions-his:100. openg7250 says checklist 1 and release notes 2 follow in spec's next commit; items 3 and 4 must come too.
  - F2: the checklist item for fw's and tb's 0153 follow-ups.

## Clean-room
Decision lists. No stock behaviour.
