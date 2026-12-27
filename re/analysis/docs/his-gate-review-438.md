# HIS gate review 438: spec/draft a3714140..90f76635

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 90f76635.

## Range
- a3714140 is an ancestor of origin/spec/draft 90f76635. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -2): analysis/r1.0-pr-checklist.md (section 5's 0153 follow-up item).
- Saved in .work/clean-room/r438/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The 0153 follow-up item** (433 F2) adds g7250ctl as an owner:
  - its `measure rfpath` derivation (`t_rf_off` = 98.75 ms − `t_settle`) must take 97.75 ms, or the measurement build refuses the pair it derives;
  - fw-m4 has moved ctl's sample pairs in the radio tests (91 040 µs);
  - a ctl commit on ctl/mit-m4 follows.
  - The item stays open until fw's checks, tb's rows and ctl's derivation follow, gate-cleared.
- **Safety.** Until ctl follows, the mismatch fails safe. A ctl-derived pair sums to 98.75 ms, so once fw's LatencyOver takes 97.75 the measurement build refuses it (no key), and it never keys on a pair over the budget.
- **For when fw's 0153 change lands.** The measurement build cannot key with a ctl-derived pair until ctl's commit is in as well. That is an ordering note for the 0153 set's use, not a finding.
- **ctl** here is the host tool g7250ctl, not the radio's controller (0023), so it is in scope.

## Clean-room
Status text. No stock behaviour.
