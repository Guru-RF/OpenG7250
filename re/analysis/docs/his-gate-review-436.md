# HIS gate review 436: spec/draft 207b738d..a3714140, and 433 to 436 whole

Verdict: **CLEARED**, no findings. 433 F1 (all five items) and F2 are closed. The range cf351edf..a3714140 (433, 434, 435, 436) clears whole.
Cleared spec/draft head: a3714140.

## Range
- 207b738d is an ancestor of origin/spec/draft a3714140. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+12 -5): his-open-questions-order.md, r1.0-pr-checklist.md, radio-day-checklist.md, open-questions-his.md, product-handover.md.
- Saved in .work/clean-room/r436/.
- The whole range cf351edf..a3714140 holds five commits: 5d506100, bc907afc, 7920c03a, 207b738d, a3714140.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "bias", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 433 F1, closed item by item
1. **radio-day-checklist.md:126.** "B10.5's 97.75 ms check, 0153". (436)
2. **release-notes-r1.0-draft.md:160.** 97.75 ms (B10.5; 0153). (435)
3. **his-open-questions-order.md:41**, row 7. 97.75 ms, "(98.75 ms before 0153)". (436)
4. **open-questions-his.md:100.** "98.75 ms (97.75 ms since 0153)", with the reason extended: the key latency includes `t_step` = 1 ms. (436)
5. **product-handover.md.** The 0153 row (434), now naming 0123's mode-1 guard moving to 97.75 ms − `t_settle` and 0116's check to 97.75. So the 0116 and 0123 rows keep their own text. (436)

A grep for 98.75 over the live documents finds only three kinds of match: the annotated lines above, the 0116 and 0123 rows that the 0153 row covers, and P-RF-3's own "98.75 ms less `t_step`". The history files (decisions 0022, 0088, 0116, 0123, past CHANGELOG entries, dated analyses) keep 98.75, rightly.

## 433 F2, closed
Checklist section 5 has a new open item (owners fw-m4 and tb; gate review 433 F2):
- fw's `calset.rs` `LatencyOver`, `provisional_rf.rs`'s mode-1 guard and its tests, and the underrun floor's `t_step`;
- tb's T-A3-76 and T-B10-32.

It also records that fw's guard is 1 ms longer meanwhile (the safe side) but accepts pairs between 97.75 and 98.75 ms that the spec refuses, and that the j5 set predates 0153 and is judged on its own rules. It is open until fw's checks and tb's rows follow, gate-cleared.

## 433 to 436 whole
- **The normative change**, as reviewed in 433:
  - A3.9a item 3's bound from the later of edge and unkey;
  - `t_step` = 1 ms, a firmware duty under A3.10;
  - B10.5, A1.12 item 1, P-RF-3, Annex P mode 1, T-A3-76 and T-B10-32 at 97.75 ms (100 − 1.25 − 1).
- **The decision lists** are at 0153 (434). The checklist and release notes are at 0153 (435).
- **The keying stop's acceptance** by ON8ST is recorded (bc907afc).
- **Safety.** Nothing weakened beyond the measurement build's mode-1 guard, 1 ms shorter. That is the cost of (a), which ON8ST accepted. Every order, wait and reaction time of A3 is unchanged, and `t_step` is a new, tighter duty.

## Clean-room
No stock behaviour. No hardware fact beyond the cleared HIS.
