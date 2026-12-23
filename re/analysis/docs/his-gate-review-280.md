# HIS gate review 280: spec/draft a55c20ec..31837d48 (docs only)

Requested by openg7250 on 2026-12-23. openg7250 named two commits, 30e234d7 and 31837d48.

## Range checks
- a55c20ec (the cleared spec head, review 273 extended) is an ancestor of 31837d48. The range
  has one commit, 31837d48, and no merges. origin/spec/draft is 31837d48. Author and committer
  are on8st.
- 30e234d7 is already an ancestor of a55c20ec. It was reviewed and cleared in review 273,
  which closed review 270's N1, so it is not part of this range.
- One file changed, 13 lines in: analysis/r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r280/spec.diff and msgs.txt.

## The change
- The checklist's TX lock audit line for the paths after 3dc9ce64 is marked done.
- It cites fw/v2-m4 7fba7df5's section 11 and gate review 279 (gate commit 3497cd8e).
- It names each path as reviewed:
  - the flash-work hold (8b798c0d);
  - the forbidden-command mask and the DRDY cost (eec20e76);
  - the EXTI mask (6d5b7890);
  - the DMA priorities (dedd9601);
  - the threshold-mode build (45e5017c).
- faaee627 and bcec14b3 are on no audited path.
- fw/v2-m1 stays at dedd9601 for the pending count and takes 45e5017c and the audit after it.

## The four checks
- **Traceability:** no hardware statement. The line repeats review 279's findings correctly.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** docs only.

## Scans
- **Token scan of the added lines:** latch, EXTI, DMA, TIM6 and bias. All are cleared names.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared spec head is now 31837d48.
